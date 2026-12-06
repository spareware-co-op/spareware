//! Keeps a project's derived shapes up to date. The orderer commits an edit's inputs at once and
//! leaves regeneration to this, as note A05 says, so a slow rebuild never holds up the log.
//!
//! Everything written here is derived: bodies and display records under their content IDs, what
//! each element built to, the area index, the display index ([`crate::display_index`]), each
//! document's elements listed by kind, and which
//! elements build from parameter values. It isn't in any log, because the log can make it again. [`Regenerator::rebuild`] does exactly that, and
//! the tests check it gives the same bytes.
//!
//! Large records go to file storage, linked by hash, because a store holds small values well: note
//! A06 measured a 16 MB record taking 60 ms to write, and a view rarely needs all of it.
//!
//! Note A05's checkpoints start here: each pass returns the bodies it built, and the server appends
//! them to the log in a checkpoint entry, which every browser compares with what it built itself.
//! A pass also says where it began and whether another pass regenerated part of the log under it
//! (another server's): a body is what the log builds only at the point its own pass reached, and
//! [`Regenerator::catch_up_alone`] keeps a pass to one unbroken stretch of the log, so a checkpoint
//! can name each body with a point it holds at.
//!
//! One regenerator runs one pass of a project at a time ([`crate::turns`], piece A114): the
//! server's shape keeper and a read that catches up for itself share it, and the second to come
//! waits for the first and begins where it ended, so nothing is built twice. Passes on two servers
//! still meet only in the store, where the cursor lets one win.
//!
//! Types, a document's parameter table and its levels have no shape: they are listed by kind and
//! never built. A recipe that names a parameter is filled first ([`crate::parameters::filled`]),
//! and one that reads its top tie next ([`crate::levels::filled`]), a stair laid out from it
//! ([`crate::stairs::filled`]), a railing along its path or its stair
//! ([`crate::railings::filled`]; its `reads` row lists its stair and the stair's levels, and a
//! stair that changes builds its railings again); an element's place is its base level's
//! ([`crate::levels::placed`]). Each element is listed under `reads` with every
//! record it reads (the parameter table, its type, its levels), so a change to any of them, or
//! its deletion, builds it again in the same pass. A shape is then the same however the log was
//! reached.
//!
//! A host is built with what is hosted on it ([`Geometry::build_hosting`]): a wall with each door
//! whose record names it as host ([`crate::hosting`]), in the order of their keys, each where its
//! record puts it in the wall's frame. The same `reads` rows keep this up to date: a hosted
//! element's row names its host, and its host's row lists it. So a change to a door builds its
//! wall again (the host it had and the host it has), and a change to a wall builds each of its
//! doors again, because a door's place is read from its wall: a door moves with its wall and its
//! record is not rewritten. Each such rebuild is one step deep, from the record each built row
//! names, as the elements of a changed type are.
//!
//! A layered wall is built with its joints with the walls it meets ([`crate::joins`]): its recipe
//! is filled with them as regeneration has reached, and its `reads` row lists every wall that
//! filling read (the walls it meets, and the walls they meet). When a wall is built, the walls its
//! row listed before and lists now are built again too, one step deep: so drawing, moving,
//! retyping or deleting a wall builds every wall it meets or met again, and the joints are the
//! same however the log was reached.
//!
//! A placed family (`family.instance`, job 6.4) is hosted the same way and rides the same rows:
//! it is seated in its wall ([`crate::hosting::seat`]: its place and its turn, read from the wall
//! each time, never stored), both in its own build and in the wall's, so the solids it is built
//! with and the opening its wall cuts are in one place. In a wall at an angle every hosted
//! element is seated so (piece A83: its seat in place of a turn, the same in both builds). A wall moved, or its type changed, builds
//! it again with the wall; a change to its own record (its type, or the recipe version it names)
//! builds its wall again; nothing else is. One of a family the document holds (job 7.6) reads
//! the family's record too: its `reads` row names it, so a family's record written again builds
//! every copy that names it, and their walls with them.
//!
//! A floor is cut by its openings, which are hosted on it as a door is on a wall, and by every
//! shaft of its document that passes wholly through its thickness (construct-openings' `reach`,
//! from the heights their levels give them as regeneration has reached them). A shaft is hosted
//! on nothing: a floor reads the document's shafts by their kind rows each time it is built, so a
//! floor made later inside a shaft's reach is cut too, and a floor beside or outside its reach is
//! not. A shaft's own reads row lists its base and top levels, so a level's move builds it again;
//! and a shaft built again builds every floor of its document again, one step deep, so a floor
//! that entered or left its reach follows. A shaft that ends inside a floor's thickness fails that
//! floor's build, naming the shaft and which end.
//!
//! A room is found from the walls of its level ([`crate::rooms`]): its recipe is filled with its
//! loop as regeneration has reached those walls, and its `reads` row lists the walls the loop runs
//! along. Curtain walls and columns are walls here when they bound rooms, and what bounds rooms is
//! read with the tools' room bounding defaults the regenerator is handed
//! ([`Regenerator::with_bounds`], job 6.3b); an element of a kind a room reads that does not bound
//! is held with no outline, so a change of its Room Bounding reaches the rooms round it as a wall
//! that comes or goes does. A wall that changes, is made or is deleted builds again the rooms on the levels it was
//! and is on that it can reach: every room whose loop the pass does not hold or that has none, and
//! every room whose loop's box meets where the outlines of the walls built again for it were or
//! are (a loop changes only where an outline enters, leaves or crosses its box); every room of the
//! level when one of those outlines was not held, or the room search refuses one. A room that
//! changes builds again the rooms of its levels after it in key order that it can reach: those
//! whose loop's box holds where its point was or is, and those with no loop (only a room before
//! another in one loop makes the other redundant). Every room of the levels of the walls and rooms
//! built again for a record with no shape (a wall type made thicker, a level moved) is built again
//! after them all, so no room keeps a wall's old outline. One step deep, as above. A room that is
//! not enclosed, or redundant, keeps its record and its built row says so. What each room is built
//! to is the same as building every room of the level would give: construct-api's
//! `tests/replay_work.rs` holds each to its loop found among every wall after a run of edits.
//!
//! A site (job 14.16) has no shape but its tiles ([`crate::sites`]): its own record and the points
//! of each of its cells are listed by kind and read, and each tile's `reads` row lists its site's
//! record and every points record it was filled from. A command that changes a site writes many of
//! its records in one entry, so its tiles are built again once that whole entry is in, never
//! between two of its changes: once each, however many of the records it reads the entry changed,
//! and not at all when the tile was built for its own change after the last of them (`Later`).
//! One scan of the `reads` rows finds them for the whole entry, so making a site of thousands of
//! cells scans once, not once a cell.
//!
//! The walls a wall's joints and a room's loop are found among are read from the kind index once
//! for a pass and kept in step with every kind row the pass writes ([`Documents`]), so a build
//! reads the walls near it and not every wall of the document; when a pass commits, they are kept
//! for the next pass, which takes them only where regeneration still stands where this one left
//! it ([`Kept`]). So the work of an entry follows what it touches, not the size of the model.

use crate::display_index;
use crate::hosting::{self, Hosting};
use crate::joins;
use crate::levels;
use crate::parameters::{self, At};
use crate::pass_plan::{Box2, Documents, Kept, Loop, Shape, boxes_meet};
use crate::rooms;
use crate::sites::Filled;
use crate::turns::Turns;
use construct_model::element::{Element, Placement};
use construct_model::geometry::{Built, Edition, Geometry, GeometryError, Hosted, Recipe};
use construct_model::keys::{Place, list};
use construct_model::rows::{BuiltElement, BuiltResult, DisplayRef, Model, Reads, Stored};
use construct_openings::{Reach, SHAFT_KIND, Shaft, is_shaft_record, reach};
use construct_params::{Length, Value as ParamValue};
use construct_rooms::{Bounds, Span};
use kit_core::Id;
use kit_ops::sha256_hex;
use kit_store::key::list as kit_list;
use kit_store::{FileStore, Kv, Reader, Scope, StoreError, Txn, from_row, read_row, to_row};
use kit_sync::read_log;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Entries taken in one transaction.
const BATCH: u64 = 256;
/// The most tries at reaching the end of a log others keep adding to, at clearing a project's
/// derived rows while another writer keeps changing them, and, in a row, at a step that the store
/// keeps refusing because another writer won the cursor: a pass holds its project's turn
/// ([`crate::turns`]) and gives it back at this many, so a server that keeps winning cannot hold a
/// project's reads for ever.
pub const CATCH_UP_TRIES: usize = 8;
/// The most cells one element may index under. One request must not be able to ask for millions.
const MOST_CELLS: i64 = 4096;
/// Bytes kept in the store itself. Above this, a record goes to file storage.
const IN_STORE_BYTES: usize = 256 * 1024;
/// Cells are 5 m squares of a level of a document.
const CELL_MM: i64 = 5000;

fn damaged(what: impl std::fmt::Display) -> StoreError {
    StoreError::Damaged(what.to_string())
}

fn id(hash: &str) -> Result<Id, StoreError> {
    Id::parse(hash).map_err(damaged)
}

/// Every cell of a rectangle, as (x, y).
#[must_use]
pub fn cells_between(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<(i64, i64)> {
    let mut found = Vec::new();
    for x in x0.div_euclid(CELL_MM)..=x1.div_euclid(CELL_MM) {
        for y in y0.div_euclid(CELL_MM)..=y1.div_euclid(CELL_MM) {
            found.push((x, y));
        }
    }
    found
}

/// What one pass did: the body each element built to, by document, and how far it got.
#[derive(Debug, Default, PartialEq)]
pub struct Pass {
    /// Where regeneration stood when the pass first looked: the log number it found regenerated
    /// through. `None` until it has looked.
    pub from: Option<u64>,
    /// The log number it regenerated through.
    pub through: u64,
    /// Whether another pass moved regeneration on between two of this one's steps (another
    /// server's, or a rebuild's clear run apart from this regenerator: on one regenerator a
    /// project's passes take turns): it found the log regenerated somewhere other than where its
    /// last step left it; or the pass gave up after [`CATCH_UP_TRIES`] steps in a row that the
    /// store refused because another writer won the cursor.
    pub overtaken: bool,
    /// The body content ID each element built to, by document and then by element.
    pub bodies: BTreeMap<Id, BTreeMap<Id, Id>>,
}

impl Pass {
    /// Adds the pass that came after this one: `through` and what it built are the later pass's
    /// on top of this one's, and `from` stays where this one began. `bodies` only adds up: an
    /// element a later pass removed stays in the sum, so it says which elements were built, not
    /// what stands (nothing reads it that way today).
    fn absorb(&mut self, later: Self) {
        if self.from.is_none() {
            self.from = later.from;
        }
        self.through = later.through;
        self.overtaken |= later.overtaken;
        for (document, bodies) in later.bodies {
            self.bodies.entry(document).or_default().extend(bodies);
        }
    }
}

/// How one step of a pass ended.
enum Step {
    /// Regeneration has reached the end of the log, or (`alone`) another pass overtook this one.
    Done,
    /// A batch landed, and the log was longer: its head when the step read it.
    Moved { head: u64 },
    /// The store refused the commit because another writer won the cursor; nothing landed.
    Refused,
}

/// Keeps one store's derived shapes up to date with its logs.
pub struct Regenerator<K: Kv, F: FileStore> {
    kv: K,
    files: F,
    geometry: Arc<dyn Geometry>,
    /// The walls each project's last pass left, for the next ([`Kept`]).
    kept: Mutex<Kept>,
    /// The tools' room bounding defaults rooms are found with ([`Regenerator::with_bounds`]).
    bounds: Bounds,
    /// Whether this server's one task that builds display indexes has been started.
    indexer: AtomicBool,
    /// Each project's turn: one pass of a project at a time ([`crate::turns`]).
    turns: Turns,
    /// How many tiles it has built in runs together ([`Regenerator::built_together`]).
    together: AtomicUsize,
}

impl<K: Kv, F: FileStore> Regenerator<K, F> {
    /// A regenerator over a store and its file storage, building with `geometry`. It finds rooms
    /// bounded by room separation lines alone until it is handed the tools' room bounding
    /// defaults ([`Regenerator::with_bounds`]), as a server's is.
    pub fn new(kv: K, files: F, geometry: Arc<dyn Geometry>) -> Self {
        Self {
            kv,
            files,
            geometry,
            kept: Mutex::new(Kept::default()),
            bounds: Bounds::NONE,
            indexer: AtomicBool::new(false),
            turns: Turns::default(),
            together: AtomicUsize::new(0),
        }
    }

    /// How many of a site's tiles this regenerator has filled and built in runs together, side by
    /// side (`Regenerator::tiles_built`), counting a step the store turned back: how a test or a
    /// log sees that a run went together, the rows being the same either way.
    pub fn built_together(&self) -> usize {
        self.together.load(Ordering::Relaxed)
    }

    /// Takes the right to run this server's one task that builds display indexes
    /// ([`display_index::Sweeper`]): true the first time, false after.
    pub fn claim_indexer(&self) -> bool {
        !self.indexer.swap(true, Ordering::SeqCst)
    }

    /// The same regenerator, finding rooms among the elements that bound them by `bounds`: the
    /// tools' declarations (construct-api's `Tools::bounds`), handed in by whatever runs it.
    #[must_use]
    pub fn with_bounds(self, bounds: Bounds) -> Self {
        Self { bounds, ..self }
    }

    /// The walls kept for `project` at log number `through`, or none.
    fn take_walls(&self, project: &Id, through: u64) -> Documents {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(project, through)
            .bounded(self.bounds)
    }

    /// Keeps `documents` as `project`'s walls at log number `through`, for the next pass.
    fn keep_walls(&self, project: &Id, through: u64, documents: Documents) {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .keep(project, through, documents);
    }

    /// Brings a project's shapes up to the end of its log. Safe to run on any server, any number
    /// of times: the store lets one pass win and the others start again from where it stopped.
    /// On one regenerator it first waits for the project's turn ([`crate::turns`]): a pass of the
    /// project already running ends first, and this one begins where it ended. The pass is
    /// bounded, so it may end short of the log's end (the private `pass`'s rules): the caller
    /// then asks again, as [`Regenerator::caught_up`] does a bounded number of times.
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the store fails or holds a record it can't read.
    pub async fn catch_up(&self, project: &Id) -> Result<Pass, StoreError> {
        let _turn = self.turns.take(project).await;
        self.pass(project, false).await
    }

    /// The steps of one pass, to the end of the log or, `alone`, to where another pass overtook
    /// it. The caller holds the project's turn, so the pass is bounded, and ends early (the
    /// caller asks again, as [`Regenerator::caught_up`] does) when
    /// - [`CATCH_UP_TRIES`] steps in a row were refused by the store because another writer won
    ///   the cursor: the pass is then marked [`Pass::overtaken`], and what it built before stays
    ///   built; or
    /// - it has regenerated through the head of the log as its first step found it: entries added
    ///   since wait for the next pass, so edits arriving as fast as steps land cannot hold the
    ///   turn.
    async fn pass(&self, project: &Id, alone: bool) -> Result<Pass, StoreError> {
        let mut pass = Pass::default();
        let mut limit = None;
        let mut refused = 0_usize;
        loop {
            match self.step(project, &mut pass, alone).await? {
                Step::Done => return Ok(pass),
                Step::Moved { head } => {
                    refused = 0;
                    if pass.through >= *limit.get_or_insert(head) {
                        return Ok(pass);
                    }
                }
                Step::Refused => {
                    refused = refused.saturating_add(1);
                    if refused >= CATCH_UP_TRIES {
                        pass.overtaken = true;
                        return Ok(pass);
                    }
                }
            }
        }
    }

    /// Brings a project's shapes on towards the end of its log, as [`Regenerator::catch_up`]
    /// does, but stops where another pass has moved regeneration on under it
    /// ([`Pass::overtaken`]; then the caller asks again). So every body it hands back was built
    /// by this pass over one unbroken stretch of the log, from [`Pass::from`] to
    /// [`Pass::through`], and is what the log builds at `through`: what a checkpoint may name
    /// with that point (the server's `shapes`). A pass that ran on across another's work holds
    /// bodies built before that work, which may have built the same elements again. It takes the
    /// project's turn as [`Regenerator::catch_up`] does, so on one regenerator only another
    /// server's pass can overtake it.
    ///
    /// # Errors
    ///
    /// As [`Regenerator::catch_up`].
    pub async fn catch_up_alone(&self, project: &Id) -> Result<Pass, StoreError> {
        let _turn = self.turns.take(project).await;
        self.pass(project, true).await
    }

    /// Throws a project's derived rows away and makes them again from its log, which is only safe
    /// because nothing here is the truth. Files stay: they are named by their hash, so the same
    /// bytes come back to the same place. An operator's tool, for a project nobody is editing;
    /// a server's own regeneration may still run meanwhile (its checkpoints add to the log), and
    /// the two settle as two servers do. On one regenerator it holds the project's turn from the
    /// clear to the end of the pass after it, as any pass does ([`crate::turns`]).
    ///
    /// The rows and the cursor go in one transaction that reads what it deletes. A server's pass
    /// writes the same cursor, so the store lets only one of the two win: if the pass wins, the
    /// clear finds a conflict and runs again on what the pass left; if the clear wins, the pass
    /// finds a conflict and starts again from nothing. Cleared in parts, as this once was, a
    /// conflict on a later part failed the rebuild, and a pass between two parts could leave a
    /// cursor over rows a later part then deleted.
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the store fails or holds a record it can't read, when another
    /// writer kept changing the project through every try at clearing it, or when regeneration
    /// after the clear stopped short of the head ([`Regenerator::catch_up_to_head`]: the error says
    /// where): it never returns success short of the end of the log.
    pub async fn rebuild(&self, project: &Id) -> Result<Pass, StoreError> {
        let _turn = self.turns.take(project).await;
        for _ in 0..CATCH_UP_TRIES {
            let mut txn = self.kv.begin().await?;
            if let Err(e) = clear(&mut txn, project).await {
                let _ = txn.rollback().await;
                return Err(e);
            }
            match txn.commit().await {
                Ok(()) => return self.passes_to_head(project, true).await,
                // Another writer changed a row this was clearing: clear what it left.
                Err(StoreError::Conflict) => {}
                Err(e) => return Err(e),
            }
        }
        Err(StoreError::Unavailable(
            "this project is being regenerated too often to clear".to_owned(),
        ))
    }

    /// Builds each element's recipe again and compares it with what is stored, bytes included.
    /// Returns how many shapes it checked: types and the parameter table have none, and are
    /// passed over. A mismatch here is the failure checkpoints look for. It also compares the
    /// display index with the built rows ([`display_index::check`]).
    ///
    /// # Errors
    ///
    /// What differs, or what could not be read, in words.
    pub async fn verify(&self, project: &Id) -> Result<usize, String> {
        let fault = |e: StoreError| e.to_string();
        let mut snapshot = self.caught_up(project).await.map_err(fault)?;
        let pairs = snapshot
            .scan(&kit_list::all_pieces(project))
            .await
            .map_err(fault)?;
        let mut checked = 0_usize;
        let mut walls = Documents::new(self.bounds);
        for (key, row) in &pairs {
            let Some(kit_store::Place::Piece {
                document, piece, ..
            }) = key.parse()
            else {
                return Err(format!("{key} isn't a piece"));
            };
            let hash = id(&from_row::<String>(row).map_err(fault)?).map_err(fault)?;
            let record = kit_store::Place::Record {
                project: project.clone(),
                hash: hash.clone(),
            };
            let element: Option<Element> = read_row(&mut snapshot, &record.key())
                .await
                .map_err(fault)?;
            let element = element.ok_or_else(|| format!("{piece}: its record is missing"))?;
            if !parameters::has_shape(&element) {
                continue;
            }
            let reads = Place::Reads {
                project: project.clone(),
                document: document.clone(),
                element: piece.clone(),
            };
            let reads: Option<Reads> =
                read_row(&mut snapshot, &reads.key()).await.map_err(fault)?;
            let hosted = reads.map(|r| r.hosted).unwrap_or_default();
            let place = Place::Built {
                project: project.clone(),
                document: document.clone(),
                element: piece.clone(),
            };
            let row: Option<BuiltElement> =
                read_row(&mut snapshot, &place.key()).await.map_err(fault)?;
            let row = row.ok_or_else(|| format!("{piece}: never regenerated"))?;
            if row.input != hash {
                return Err(format!("{piece}: built from an old record"));
            }
            let wanted = edition_of(&mut snapshot, project, &document)
                .await
                .map_err(fault)?;
            let inputs = inputs(
                &mut snapshot,
                project,
                &document,
                &wanted,
                &element,
                &hosted,
                &mut walls,
                None,
            )
            .await
            .map_err(fault)?;
            match (self.make(&wanted, &inputs), row.result) {
                (Ok((built, _)), BuiltResult::Shape { body, displays, .. }) => {
                    if built.body_id() != body.as_str() {
                        return Err(format!("{piece}: its body doesn't match its recipe"));
                    }
                    self.verify_stored(&mut snapshot, project, &built, &displays)
                        .await?;
                }
                (Err(error), BuiltResult::Failed { code, .. }) if error.code == code => {}
                _ => return Err(format!("{piece}: it built differently this time")),
            }
            checked = checked.saturating_add(1);
        }
        display_index::check(&mut snapshot, project).await?;
        Ok(checked)
    }

    async fn verify_stored(
        &self,
        snapshot: &mut K::Snapshot,
        project: &Id,
        built: &Built,
        displays: &[DisplayRef],
    ) -> Result<(), String> {
        let fault = |e: StoreError| e.to_string();
        let mut records = vec![(
            Place::Body {
                project: project.clone(),
                id: id(&built.body_id()).map_err(fault)?,
            },
            built.body.clone(),
        )];
        for (display, built) in displays.iter().zip(&built.displays) {
            let place = Place::Display {
                project: project.clone(),
                id: display.id.clone(),
            };
            records.push((place, built.bytes()));
        }
        for (place, bytes) in records {
            let stored: Option<Stored> = read_row(snapshot, &place.key()).await.map_err(fault)?;
            let stored = stored.ok_or_else(|| format!("{}: not stored", place.key()))?;
            let hash = id(&sha256_hex(&bytes)).map_err(fault)?;
            if self.read_bytes(&stored, &hash).await.map_err(fault)? != bytes {
                return Err(format!("{}: stored bytes differ", place.key()));
            }
        }
        Ok(())
    }

    /// A snapshot in which regeneration has reached the end of the log. A running server may add
    /// to the log meanwhile, so this looks again a few times before giving up.
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the store fails, or when the log kept growing past every try.
    pub async fn caught_up(&self, project: &Id) -> Result<K::Snapshot, StoreError> {
        for _ in 0..CATCH_UP_TRIES {
            self.catch_up(project).await?;
            let (snapshot, through, head) = self.standing(project).await?;
            if through >= head {
                return Ok(snapshot);
            }
        }
        Err(StoreError::Unavailable(
            "this project is being edited too quickly to stop and look at".to_owned(),
        ))
    }

    /// A snapshot, with how far regeneration stands in it and how long the log is.
    async fn standing(&self, project: &Id) -> Result<(K::Snapshot, u64, u64), StoreError> {
        let scope = Scope::Project(project.clone());
        let cursor = Place::Regenerated {
            project: project.clone(),
        }
        .key();
        let mut snapshot = self.kv.snapshot().await?;
        let head: u64 = read_row(&mut snapshot, &scope.head()).await?.unwrap_or(0);
        let through: u64 = read_row(&mut snapshot, &cursor).await?.unwrap_or(0);
        Ok((snapshot, through, head))
    }

    /// Passes until regeneration has reached the end of the log as it stands when this is called
    /// (the target, taken once: entries added meanwhile are not chased), for a caller that must
    /// know it is there, since one pass may end short of the head ([`Regenerator::catch_up`]).
    /// Fails, saying where it stopped and the target, when [`CATCH_UP_TRIES`] passes do not reach
    /// it. The passes' results are added up ([`Pass::absorb`]). `has_turn`: the caller already
    /// holds the project's turn; otherwise each pass takes it.
    async fn passes_to_head(&self, project: &Id, has_turn: bool) -> Result<Pass, StoreError> {
        let (_, mut through, target) = self.standing(project).await?;
        let mut all = Pass::default();
        for _ in 0..CATCH_UP_TRIES {
            let pass = if has_turn {
                self.pass(project, false).await?
            } else {
                self.catch_up(project).await?
            };
            through = pass.through;
            all.absorb(pass);
            if through >= target {
                return Ok(all);
            }
        }
        Err(StoreError::Unavailable(format!(
            "regeneration stopped at {through} of {target}: another writer kept winning the cursor"
        )))
    }

    /// As [`Regenerator::catch_up`], but never returns short of the head as it stands when this is
    /// called: it passes again, as [`Regenerator::caught_up`] does, until regeneration stands
    /// there (entries added meanwhile are not chased), and fails with an error saying where it
    /// stopped when the tries run out. For what must know the project is regenerated (the seed,
    /// the operators' tools).
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when the store fails, or when regeneration stopped short of the head.
    pub async fn catch_up_to_head(&self, project: &Id) -> Result<Pass, StoreError> {
        self.passes_to_head(project, false).await
    }

    /// Builds an element for a document, with what is hosted on it, and works out where it sits. A
    /// document runs one edition; if this server has another, the element stays unbuilt and says
    /// so, because building it here would give different bytes under the same recipe.
    fn make(
        &self,
        wanted: &Edition,
        inputs: &Inputs,
    ) -> Result<(Built, Vec<(i64, i64)>), GeometryError> {
        build(&*self.geometry, wanted, inputs)
    }

    /// One batch of the log, in one transaction: [`Step::Done`] when there's nothing more to do.
    ///
    /// The cursor is read in the transaction that moves it. The store sees a conflict only
    /// between two writers of one key, so a cursor read beforehand, from a snapshot, could be
    /// older than one another writer (a server, or a rebuild's clear) committed in between, and
    /// this would write it back without a conflict: entries applied twice, or a cursor over rows
    /// that had just been cleared.
    ///
    /// `alone`: stop, doing nothing, where another pass has moved regeneration on since this
    /// pass's last step ([`Regenerator::catch_up_alone`]).
    async fn step(&self, project: &Id, pass: &mut Pass, alone: bool) -> Result<Step, StoreError> {
        let mut txn = self.kv.begin().await?;
        let mut built = Vec::new();
        let mut walls = Documents::new(self.bounds);
        let moved = self
            .step_in(&mut txn, project, pass, &mut built, alone, &mut walls)
            .await;
        let (to, head) = match moved {
            Ok(Some(moved)) => moved,
            Ok(None) => {
                let _ = txn.rollback().await;
                return Ok(Step::Done);
            }
            Err(e) => {
                let _ = txn.rollback().await;
                return Err(e);
            }
        };
        match txn.commit().await {
            Ok(()) => {
                self.keep_walls(project, to, walls);
                pass.through = to;
                for (document, element, body) in built {
                    let bodies = pass.bodies.entry(document).or_default();
                    match body {
                        Some(body) => bodies.insert(element, body),
                        None => bodies.remove(&element),
                    };
                }
                Ok(if to >= head {
                    Step::Done
                } else {
                    Step::Moved { head }
                })
            }
            // Another server is on the same work, or the store blinked: look again.
            Err(StoreError::Conflict) => Ok(Step::Refused),
            Err(e) => Err(e),
        }
    }

    /// Reads where regeneration stands and regenerates the next batch in `txn`, moving the cursor
    /// on: how far it moved it, and the head it read. Nothing when the log is all regenerated, or
    /// when `alone` and another pass has moved the cursor since this pass's last step. `walls` are
    /// the walls the last pass kept when regeneration stands where it left it, else read afresh as
    /// builds need them ([`Kept`]).
    async fn step_in(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        pass: &mut Pass,
        built: &mut Vec<(Id, Id, Option<Id>)>,
        alone: bool,
        walls: &mut Documents,
    ) -> Result<Option<(u64, u64)>, StoreError> {
        let scope = Scope::Project(project.clone());
        let cursor = Place::Regenerated {
            project: project.clone(),
        }
        .key();
        let through: u64 = read_row(txn, &cursor).await?.unwrap_or(0);
        // The cursor is where this pass's last step left it (its commit, or the cursor it read
        // before a conflict) unless another pass committed in between.
        if pass.from.is_some() && through != pass.through {
            pass.overtaken = true;
            if alone {
                return Ok(None);
            }
        }
        pass.from.get_or_insert(through);
        pass.through = through;
        *walls = self.take_walls(project, through);
        let head: u64 = read_row(txn, &scope.head()).await?.unwrap_or(0);
        if through >= head {
            self.keep_walls(project, through, std::mem::take(walls));
            return Ok(None);
        }
        let to = head.min(through.saturating_add(BATCH));
        let entries = read_log(txn, &scope, through, to).await?;
        for entry in &entries {
            let mut later = Later::default();
            let mut rest = entry.changes.as_slice();
            while let Some(change) = rest.first() {
                // A run of a site's tiles written one after another is filled and built together.
                let run = tile_run(txn, project, rest).await?;
                if run.len() > 1 {
                    // Each step boxed, so this pass's future holds a pointer to it, not its state.
                    let done = Box::pin(self.tiles_built(txn, project, &entry.target, &run, walls))
                        .await?;
                    for (tile, (body, fed)) in run.iter().zip(done) {
                        Box::pin(self.with_readers(
                            txn,
                            project,
                            &entry.target,
                            &tile.id,
                            (body, fed),
                            built,
                            &mut later,
                            walls,
                        ))
                        .await?;
                    }
                    rest = rest.get(run.len()..).unwrap_or_default();
                    continue;
                }
                Box::pin(self.regenerate_with_readers(
                    txn,
                    project,
                    &entry.target,
                    change,
                    built,
                    &mut later,
                    walls,
                ))
                .await?;
                rest = rest.get(1..).unwrap_or_default();
            }
            Box::pin(self.tiles_again(txn, project, &entry.target, &later, built, walls)).await?;
        }
        // The display index's marker moves with the cursor, in this transaction, when the index
        // was complete where the cursor stood: every built row this step wrote has its index rows.
        display_index::advance(txn, project, through, to).await?;
        txn.put(cursor, to_row(&to)?).await?;
        Ok(Some((to, head)))
    }

    /// Rebuilds the element a change names, and then what reads it: if it is a record with no
    /// shape (a type, the parameter table, a level), every element listed as reading it; if it has
    /// a shape, the hosts it had and has, and the elements hosted on it. A site's record or a
    /// cell's points go on `later`, their tiles built again once the whole entry is in
    /// ([`Regenerator::tiles_again`]). Each body built goes on `built`.
    #[allow(
        clippy::too_many_arguments,
        reason = "the change, and the pass's bodies, site records and walls"
    )]
    async fn regenerate_with_readers(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        change: &kit_ops::Change,
        built: &mut Vec<(Id, Id, Option<Id>)>,
        later: &mut Later,
        walls: &mut Documents,
    ) -> Result<(), StoreError> {
        let done = self
            .regenerate(
                txn,
                project,
                document,
                &change.piece,
                change.before.as_ref(),
                change.after.as_ref(),
                walls,
            )
            .await?;
        self.with_readers(
            txn,
            project,
            document,
            &change.piece,
            done,
            built,
            later,
            walls,
        )
        .await
    }

    /// What [`Regenerator::regenerate_with_readers`] does once `piece` is built (`done`, its body
    /// and what it feeds): its body listed on `built`, and what reads it built again.
    #[allow(
        clippy::too_many_arguments,
        reason = "the element built, and the pass's bodies, site records and walls"
    )]
    async fn with_readers(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        piece: &Id,
        done: (Option<Id>, Option<Fed>),
        built: &mut Vec<(Id, Id, Option<Id>)>,
        later: &mut Later,
        walls: &mut Documents,
    ) -> Result<(), StoreError> {
        let (body, fed) = done;
        built.push((document.clone(), piece.clone(), body));
        let read = match fed {
            None => return Ok(()),
            Some(Fed::Shape {
                hosts,
                hosted,
                joined,
                spaces,
                reach,
                areas,
                across,
            }) => {
                let fed = hosts.iter().chain(&hosted).chain(&joined);
                let (touched, more) = self
                    .dependents(txn, project, document, fed, built, walls)
                    .await?;
                let reach = match reach {
                    RoomReach::Walls(own) => RoomReach::Walls(own.and(touched)),
                    other => other,
                };
                self.railings_on(txn, project, document, piece, built, walls)
                    .await?;
                let rooms = Spaces {
                    levels: &spaces,
                    across: &across.and(more),
                    reach: &reach,
                };
                return self
                    .rooms_around(txn, project, document, piece, &rooms, areas, built, walls)
                    .await;
            }
            Some(Fed::Site(read)) => {
                later.add(&read, built.len());
                return Ok(());
            }
            Some(Fed::Read(read)) => read,
        };
        // The rooms of every level a wall or room built again here stands on are found again
        // after them all, so a room is never left round a wall's old outline.
        let mut levels: BTreeSet<Id> = BTreeSet::new();
        let mut across = Across::default();
        for (key, row) in txn.scan(&list::reads(project, document)).await? {
            let Some(Place::Reads { element, .. }) = Place::parse(&key) else {
                continue;
            };
            let reads: Reads = from_row(&row)?;
            if !reads.reads(read.as_str()) {
                continue;
            }
            let Some((body, fed)) = self.again(txn, project, document, &element, walls).await?
            else {
                continue;
            };
            built.push((document.clone(), element, body));
            if let Some(Fed::Shape {
                hosts,
                hosted,
                joined,
                spaces,
                across: theirs,
                ..
            }) = fed
            {
                levels.extend(spaces);
                let fed = hosts.iter().chain(&hosted).chain(&joined);
                let (_, more) = self
                    .dependents(txn, project, document, fed, built, walls)
                    .await?;
                across = across.and(theirs).and(more);
            }
        }
        let levels: Vec<Id> = levels.into_iter().collect();
        let every = RoomReach::Walls(Touched::All);
        let rooms = Spaces {
            levels: &levels,
            across: &across,
            reach: &every,
        };
        self.rooms_around(txn, project, document, &read, &rooms, false, built, walls)
            .await
    }

    /// Builds again, once and in key order, every element whose `reads` row lists one of the site
    /// records the entry changed (`later`): only a site's tiles read them, and a tile feeds
    /// nothing. Not one built for its own change after the last of them, from the whole entry
    /// already.
    async fn tiles_again(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        later: &Later,
        built: &mut Vec<(Id, Id, Option<Id>)>,
        walls: &mut Documents,
    ) -> Result<(), StoreError> {
        if later.reads.is_empty() {
            return Ok(());
        }
        let fresh: BTreeSet<&Id> = built
            .get(later.mark..)
            .unwrap_or_default()
            .iter()
            .filter(|(at, _, _)| at == document)
            .map(|(_, element, _)| element)
            .collect();
        let mut again = Vec::new();
        for (key, row) in txn.scan(&list::reads(project, document)).await? {
            let Some(Place::Reads { element, .. }) = Place::parse(&key) else {
                continue;
            };
            let reads: Reads = from_row(&row)?;
            if !fresh.contains(&element) && reads.records.iter().any(|r| later.reads.contains(r)) {
                again.push(element);
            }
        }
        // Each built again from the record it was built from, as [`Regenerator::again`] builds
        // one, in key order; a run of tiles one after another together.
        let mut run = Vec::new();
        for element in again {
            if let Some(tile) = tile_again(txn, project, document, &element).await? {
                run.push(tile);
                continue;
            }
            self.run_built(txn, project, document, &mut run, built, walls)
                .await?;
            if let Some((body, _)) = self.again(txn, project, document, &element, walls).await? {
                built.push((document.clone(), element, body));
            }
        }
        self.run_built(txn, project, document, &mut run, built, walls)
            .await
    }

    /// Builds the tiles of `run` again and empties it, listing each body on `built`: two or more
    /// together ([`Regenerator::tiles_built`]), one alone ([`Regenerator::again`]).
    async fn run_built(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        run: &mut Vec<Tile>,
        built: &mut Vec<(Id, Id, Option<Id>)>,
        walls: &mut Documents,
    ) -> Result<(), StoreError> {
        let tiles = std::mem::take(run);
        if tiles.len() > 1 {
            let done = self
                .tiles_built(txn, project, document, &tiles, walls)
                .await?;
            for (tile, (body, _)) in tiles.into_iter().zip(done) {
                built.push((document.clone(), tile.id, body));
            }
            return Ok(());
        }
        for tile in tiles {
            if let Some((body, _)) = self.again(txn, project, document, &tile.id, walls).await? {
                built.push((document.clone(), tile.id, body));
            }
        }
        Ok(())
    }

    /// Builds `tiles` of `document` as [`Regenerator::regenerate`] builds each, in order, with the
    /// work spread over the machine's cores: every tile's fill worked out together
    /// ([`crate::sites::filled_together`]), then each read and listed in order
    /// ([`Regenerator::begin`]), then every build side by side ([`crate::parallel::map`]), then
    /// each written in order ([`Regenerator::end`]). So a run of tiles is built in about the time
    /// of its slowest, and every row is what building them one after another writes: none reads
    /// another tile's rows, and a tile feeds nothing. Each tile's body and what it feeds, in order.
    async fn tiles_built(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        tiles: &[Tile],
        walls: &mut Documents,
    ) -> Result<Vec<(Option<Id>, Option<Fed>)>, StoreError> {
        self.together.fetch_add(tiles.len(), Ordering::Relaxed);
        let recipes: Vec<Recipe> = tiles.iter().map(|tile| tile.recipe.clone()).collect();
        let fills =
            crate::sites::filled_together(txn, project, document, &recipes, At::Regenerated)
                .await?;
        let mut begun = Vec::with_capacity(tiles.len());
        for (tile, filled) in tiles.iter().zip(fills) {
            let at = begin(
                txn,
                project,
                document,
                &tile.id,
                tile.before.as_ref(),
                Some(&tile.after),
                walls,
                Some(filled),
            )
            .await?;
            begun.push(at);
        }
        let geometry: &dyn Geometry = &*self.geometry;
        let made = {
            let pending: Vec<&Pending> = begun
                .iter()
                .filter_map(|at| match at {
                    Begun::Building(pending) => Some(&**pending),
                    Begun::Done(_) => None,
                })
                .collect();
            crate::parallel::map(&pending, |pending| {
                build(geometry, &pending.edition, &pending.inputs)
            })
        };
        let mut made = made.into_iter();
        let mut out = Vec::with_capacity(begun.len());
        for at in begun {
            out.push(match at {
                Begun::Done(done) => done,
                Begun::Building(pending) => {
                    // One for each pending; built here were it not.
                    let made = made
                        .next()
                        .unwrap_or_else(|| build(geometry, &pending.edition, &pending.inputs));
                    self.end(txn, project, document, *pending, made, walls)
                        .await?
                }
            });
        }
        Ok(out)
    }

    /// Builds again, one step deep, in key order, every room other than `changed` that stands on
    /// one of `spaces`' levels (the levels a changed wall, room or room separation line was and is
    /// on) or on a level whose rooms are found at a height its outlines stood or stand at
    /// ([`Across`], job 6.3c), and that the change can reach ([`RoomReach::takes`]): what it would
    /// come to is then what it is ([`rooms`]). For a changed area or area boundary line (`areas`),
    /// the areas the same way ([`Regenerator::areas_around`]).
    #[allow(
        clippy::too_many_arguments,
        reason = "the change, the rooms it reaches, and the pass's walls and bodies"
    )]
    async fn rooms_around(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        changed: &Id,
        spaces: &Spaces<'_>,
        areas: bool,
        built: &mut Vec<(Id, Id, Option<Id>)>,
        walls: &mut Documents,
    ) -> Result<(), StoreError> {
        if areas {
            return self
                .areas_around(txn, project, document, changed, spaces.levels, built, walls)
                .await;
        }
        if spaces.levels.is_empty() && spaces.across.is_nothing() {
            return Ok(());
        }
        let plan = walls.plan(txn, project, document).await?;
        let mut levels: BTreeSet<&Id> = spaces.levels.iter().collect();
        for level in plan.rooms.levels().flatten() {
            if spaces.across.reaches(plan.plane_of(level)) {
                levels.insert(level);
            }
        }
        let mut again: BTreeSet<Id> = BTreeSet::new();
        for level in levels {
            for room in plan.rooms.on_level(Some(level)) {
                if room.id != *changed
                    && spaces
                        .reach
                        .takes(&room.id, changed, plan.loops.get(&room.id))
                {
                    again.insert(room.id.clone());
                }
            }
        }
        self.dependents(txn, project, document, again.iter(), built, walls)
            .await
            .map(|_| ())
    }

    /// Builds again, one step deep, every area other than `changed` that stands on one of `spaces`
    /// (the levels a changed area or area boundary line was and is on) or whose `reads` row lists
    /// `changed` (a line its loop runs along), in key order of the kind index (piece A92).
    #[allow(
        clippy::too_many_arguments,
        reason = "the change, the areas it reaches, and the pass's walls and bodies"
    )]
    async fn areas_around(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        changed: &Id,
        spaces: &[Id],
        built: &mut Vec<(Id, Id, Option<Id>)>,
        walls: &mut Documents,
    ) -> Result<(), StoreError> {
        let Ok(kind) = Id::parse(construct_rooms::AREA_KIND) else {
            return Ok(());
        };
        let mut again = Vec::new();
        for (key, _) in txn.scan(&list::kind(project, document, &kind)).await? {
            let Some(Place::Kind { element, .. }) = Place::parse(&key) else {
                continue;
            };
            if element == *changed {
                continue;
            }
            let place = Place::Built {
                project: project.clone(),
                document: document.clone(),
                element: element.clone(),
            };
            let row: Option<BuiltElement> = read_row(txn, &place.key()).await?;
            let on = row
                .and_then(|row| row.level)
                .is_some_and(|level| spaces.contains(&level));
            let reads = Place::Reads {
                project: project.clone(),
                document: document.clone(),
                element: element.clone(),
            };
            let listed: Option<Reads> = read_row(txn, &reads.key()).await?;
            if on || listed.is_some_and(|r| r.reads(changed.as_str())) {
                again.push(element);
            }
        }
        self.dependents(txn, project, document, again.iter(), built, walls)
            .await
            .map(|_| ())
    }

    /// Builds again, one step deep, every railing whose `reads` row lists `changed` (the stair it
    /// follows), in key order ([`crate::railings`]): a stair that changes, is made or is deleted
    /// lays its railings out again.
    async fn railings_on(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        changed: &Id,
        built: &mut Vec<(Id, Id, Option<Id>)>,
        walls: &mut Documents,
    ) -> Result<(), StoreError> {
        let Ok(kind) = Id::parse(construct_railings::RAILING_KIND) else {
            return Ok(());
        };
        let mut again = Vec::new();
        for (key, _) in txn.scan(&list::kind(project, document, &kind)).await? {
            let Some(Place::Kind { element, .. }) = Place::parse(&key) else {
                continue;
            };
            if element == *changed {
                continue;
            }
            let reads = Place::Reads {
                project: project.clone(),
                document: document.clone(),
                element: element.clone(),
            };
            let listed: Option<Reads> = read_row(txn, &reads.key()).await?;
            if listed.is_some_and(|r| r.reads(changed.as_str())) {
                again.push(element);
            }
        }
        self.dependents(txn, project, document, again.iter(), built, walls)
            .await
            .map(|_| ())
    }

    /// Builds an element again from the record it had at this point in the log, which its built
    /// row names: its body, and what it feeds. Nothing when it has no built row.
    async fn again(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        element: &Id,
        walls: &mut Documents,
    ) -> Result<Option<(Option<Id>, Option<Fed>)>, StoreError> {
        let place = Place::Built {
            project: project.clone(),
            document: document.clone(),
            element: element.clone(),
        };
        let row: Option<BuiltElement> = read_row(txn, &place.key()).await?;
        let Some(row) = row else { return Ok(None) };
        let hash = row.input;
        let again = self
            .regenerate(
                txn,
                project,
                document,
                element,
                Some(&hash),
                Some(&hash),
                walls,
            )
            .await?;
        Ok(Some(again))
    }

    /// Builds each of `elements` again ([`Regenerator::again`]), one step deep: what they feed in
    /// turn is not built again for this. Where the outlines of the walls among them were and are
    /// now ([`Touched`]), and how high they stood and stand ([`Across`]).
    async fn dependents<'a>(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        elements: impl Iterator<Item = &'a Id>,
        built: &mut Vec<(Id, Id, Option<Id>)>,
        walls: &mut Documents,
    ) -> Result<(Touched, Across), StoreError> {
        let mut touched = Touched::Nothing;
        let mut across = Across::default();
        for element in elements {
            if let Some((body, fed)) = self.again(txn, project, document, element, walls).await? {
                built.push((document.clone(), element.clone(), body));
                if let Some(Fed::Shape {
                    reach: RoomReach::Walls(more),
                    across: theirs,
                    ..
                }) = fed
                {
                    touched = touched.and(more);
                    across = across.and(theirs);
                }
            }
        }
        Ok((touched, across))
    }

    /// Rebuilds one element, returning its body if it has one, and what it feeds: for a record
    /// with no shape, its readers; for an element with a shape, its hosts and what it hosts. It is
    /// read and listed ([`begin`]), built, and written ([`Regenerator::end`]).
    #[allow(
        clippy::too_many_arguments,
        reason = "one element's change, and the pass's plans"
    )]
    async fn regenerate(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        element_id: &Id,
        before: Option<&Id>,
        after: Option<&Id>,
        walls: &mut Documents,
    ) -> Result<(Option<Id>, Option<Fed>), StoreError> {
        let pending = match begin(
            txn, project, document, element_id, before, after, walls, None,
        )
        .await?
        {
            Begun::Done(done) => return Ok(done),
            Begun::Building(pending) => pending,
        };
        let made = self.make(&pending.edition, &pending.inputs);
        self.end(txn, project, document, *pending, made, walls)
            .await
    }

    /// [`Regenerator::regenerate`] after the build: the element's body, its plan cells, built row
    /// and display index written from what the build `made` of `pending`, and what it feeds.
    async fn end(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        document: &Id,
        pending: Pending,
        made: Result<(Built, Vec<(i64, i64)>), GeometryError>,
        walls: &mut Documents,
    ) -> Result<(Option<Id>, Option<Fed>), StoreError> {
        let Pending {
            element_id,
            after,
            place,
            old,
            old_host,
            new_host,
            was,
            was_shaft,
            was_grid,
            was_member,
            mut spaces,
            areas,
            hosted,
            joined_before,
            element,
            edition,
            inputs,
            now,
            point,
        } = pending;
        let (element_id, after) = (&element_id, &after);
        // Where regeneration seated it, kept in the row so that a view of the model need not
        // work it out again; an element that did not build has no seat.
        let seated = inputs
            .placement
            .as_ref()
            .ok()
            .copied()
            .filter(|_| made.is_ok());
        let placed = inputs.placed;
        let (result, cells, body) = match made {
            // An element on no level has a shape and no place in any plan.
            Ok((built, cells)) => {
                let cells = if placed.level.is_some() {
                    cells
                } else {
                    Vec::new()
                };
                let body = id(&built.body_id())?;
                let result = self.store_shape(txn, project, built).await?;
                (result, cells, Some(body))
            }
            Err(error) => {
                let result = BuiltResult::Failed {
                    code: error.code,
                    message: error.message,
                };
                (result, Vec::new(), None)
            }
        };
        if let Some(level) = &placed.level {
            for cell in area_of(project, document, level, &cells, element_id) {
                txn.put(cell.key(), to_row(&after.as_str())?).await?;
            }
        }
        let row = BuiltElement {
            input: after.clone(),
            edition,
            level: placed.level.clone(),
            elevation: placed.elevation,
            placement: seated,
            cells,
            result,
        };
        txn.put(place.key(), to_row(&row)?).await?;
        display_index::write(txn, project, document, element_id, &row).await?;
        let mut hosts: Vec<Id> = old_host.into_iter().chain(new_host).collect();
        hosts.dedup();
        if was_shaft || is_shaft_record(&element) {
            hosts.extend(of_kind(txn, project, document, construct_slabs::FLOOR_KIND).await?);
        }
        // The columns and beams that stand on a grid line that changed build again, one step
        // deep, with the beams whose ends they now stand at; a column or a beam made, moved or
        // changed builds again the beams whose ends stood within its reach before and stand
        // within it now, so their cut-backs follow it.
        let grid = was_grid || element.kind == construct_grids::GRID_KIND;
        if grid {
            hosts.extend(Box::pin(grid_readers(txn, project, document, element_id, walls)).await?);
        }
        let met = Box::pin(members_met(
            txn, project, document, walls, was_member, &element,
        ))
        .await?;
        if grid || met.is_some() {
            hosts.extend(met.into_iter().flatten());
            hosts.sort();
            hosts.dedup();
        }
        if rooms::is_spatial(&element.kind)
            && let Some(level) = &placed.level
            && !spaces.contains(level)
        {
            spaces.push(level.clone());
        }
        let joined: Vec<String> = joined_before.union(&inputs.joins).cloned().collect();
        Ok((
            body,
            Some(Fed::Shape {
                hosts,
                hosted: ids(&hosted)?,
                spaces,
                areas: areas || rooms::is_area_spatial(&element.kind),
                joined: ids(&joined)?,
                reach: was.reach(&element, now.as_ref(), point),
                across: was.across(&element, now.as_ref(), old.as_ref(), &row),
            }),
        ))
    }

    async fn store_shape(
        &self,
        txn: &mut K::Txn,
        project: &Id,
        built: Built,
    ) -> Result<BuiltResult, StoreError> {
        let body = id(&built.body_id())?;
        let key = Place::Body {
            project: project.clone(),
            id: body.clone(),
        }
        .key();
        let stored = self
            .place_bytes("bodies", body.as_str(), &built.body)
            .await?;
        txn.put(key, to_row(&stored)?).await?;
        let mut displays = Vec::new();
        for display in &built.displays {
            let bytes = display.bytes();
            let display_id = id(&sha256_hex(&bytes))?;
            let stored = self
                .place_bytes("displays", display_id.as_str(), &bytes)
                .await?;
            let key = Place::Display {
                project: project.clone(),
                id: display_id.clone(),
            }
            .key();
            txn.put(key, to_row(&stored)?).await?;
            displays.push(DisplayRef {
                lod: display.lod,
                deviation: display.deviation,
                id: display_id,
            });
        }
        Ok(BuiltResult::Shape {
            body,
            bounds: built.bounds,
            names: built.names,
            displays,
        })
    }

    /// Decides where bytes live. A file is named by its hash, so writing it twice does nothing.
    async fn place_bytes(
        &self,
        folder: &str,
        id: &str,
        bytes: &[u8],
    ) -> Result<Stored, StoreError> {
        if bytes.len() <= IN_STORE_BYTES {
            return Ok(Stored::Here {
                hex: hex::encode(bytes),
            });
        }
        let path = format!("{folder}/{id}");
        self.files.put(&path, bytes.to_vec()).await?;
        Ok(Stored::File {
            path,
            size: bytes.len() as u64,
        })
    }

    /// Reads bytes back, checking them against their name.
    ///
    /// # Errors
    ///
    /// A [`StoreError`] when they can't be read, or when they don't match their content ID.
    pub async fn read_bytes(&self, stored: &Stored, id: &Id) -> Result<Vec<u8>, StoreError> {
        let bytes = match stored {
            Stored::Here { hex } => hex::decode(hex).map_err(damaged)?,
            Stored::File { path, .. } => self.files.get(path).await?,
        };
        if sha256_hex(&bytes) != id.as_str() {
            return Err(damaged("a stored shape doesn't match its content ID"));
        }
        Ok(bytes)
    }
}

/// What a record feeds: for a record with no shape (a type, the parameter table, a level), every
/// element whose `reads` row lists it; for an element with a shape, the hosts it had and has, and
/// what is hosted on it.
enum Fed {
    Read(Id),
    /// A site's own record or the points of one of its cells: its tiles are built again once the
    /// whole entry is in ([`Later`]).
    Site(Id),
    Shape {
        /// The elements it was or is hosted on.
        hosts: Vec<Id>,
        /// The elements hosted on it, in key order.
        hosted: Vec<Id>,
        /// For a wall, a room or a room separation line ([`rooms::is_spatial`]), the levels it was
        /// and is on: the rooms on them are built again; for an area or an area boundary line
        /// (`areas`), the areas on them.
        spaces: Vec<Id>,
        /// Whether it is an area or an area boundary line ([`rooms::is_area_spatial`]).
        areas: bool,
        /// The walls its joints read, before and now, in key order: a wall it meets, or met, is
        /// built again with it.
        joined: Vec<Id>,
        /// Which rooms round it its change can reach.
        reach: RoomReach,
        /// How high its outline stood and stands, for a wall, a curtain wall or a column: the
        /// rooms of every level found at a height it stood or stands at are built again too.
        across: Across,
    },
}

/// The site records an entry changed (a site's own, a cell's points), whose tiles are built again
/// once the whole entry is in: from it all, however the command ordered its changes, and once,
/// however many of them a tile reads.
#[derive(Default)]
struct Later {
    /// Their IDs.
    reads: BTreeSet<String>,
    /// How many bodies the pass had built when the last of them was changed: a tile built after
    /// that for its own change was built from the whole entry already.
    mark: usize,
}

impl Later {
    /// Adds `read`, changed when the pass had built `mark` bodies.
    fn add(&mut self, read: &Id, mark: usize) {
        self.reads.insert(read.to_string());
        self.mark = mark;
    }
}

/// The levels a changed element's rooms are found again on: those it was and is on, and those
/// whose rooms are found at a height its outlines stood or stand at; and which of their rooms it
/// can reach.
struct Spaces<'a> {
    /// The levels it was and is on.
    levels: &'a [Id],
    /// How high its outlines stood and stand.
    across: &'a Across,
    /// Which rooms of those levels it can reach.
    reach: &'a RoomReach,
}

/// How high the outlines of walls built again stood and stand, as rooms read them (job 6.3c): a
/// room is found among what stands at its level's height, so a change to an outline reaches the
/// rooms of every level whose height it stood or stands at, whatever level it is based on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Across {
    /// How high each outline stood or stands.
    spans: Vec<Span>,
}

impl Across {
    /// What an outline reaches: `shape`, as the pass held it, or when the pass did not hold it, its
    /// element's built row `built` ([`built_span`]). Nothing for one that bounds no room or did
    /// not build; else the levels whose height it stands at. An outline whose height is not read
    /// (the old box wall's) bounds the rooms of its own level only, which the change's own levels
    /// already are.
    fn of(shape: Option<&Shape>, built: Option<&BuiltElement>) -> Self {
        let span = match shape {
            Some(shape) if shape.outline.is_none() => None,
            Some(shape) => shape.span,
            None => built.and_then(built_span),
        };
        Self {
            spans: span.into_iter().collect(),
        }
    }

    /// Both.
    fn and(mut self, other: Across) -> Self {
        self.spans.extend(other.spans);
        self
    }

    /// Whether it reaches no level beyond the change's own.
    fn is_nothing(&self) -> bool {
        self.spans.is_empty()
    }

    /// Whether it reaches the rooms of a level found at `plane` (none: a level whose height is not
    /// known).
    fn reaches(&self, plane: Option<Length>) -> bool {
        plane.is_some_and(|plane| self.spans.iter().any(|span| span.stands_at(plane)))
    }
}

/// How high an element stood by its built row: its body's box (whole millimetres in its own frame,
/// its base at the row's elevation), a millimetre wider each way, so that it takes in at least
/// every height its outline stood at. `None` for one that did not build (it bounded no room) or
/// stands on no level. The widening only chooses which levels' rooms are found again
/// (`rooms_around` adds each level a span reaches and drops none), so it can find again more
/// rooms than needed, never fewer, and no result changes: a room is found by the search alone.
fn built_span(row: &BuiltElement) -> Option<Span> {
    let BuiltResult::Shape { bounds, .. } = &row.result else {
        return None;
    };
    let base = stored_length(row.elevation.as_ref())?;
    let low = Length::checked_from_mm(bounds.min[2].checked_sub(1)?)?;
    let high = Length::checked_from_mm(bounds.max[2].checked_add(1)?)?;
    Span::up(base.checked_add(low)?, high.checked_sub(low)?)
}

/// What stood in an element's place before it was built again, as far as rooms read it.
enum Was {
    /// Nothing that bounds or is a room: no record, or one of another kind.
    Nothing,
    /// A wall, and its outline as a room read it, when the pass held it.
    Wall(Option<Shape>),
    /// A room, and its point.
    Room(Option<[i64; 2]>),
}

impl Was {
    /// What `before`, an element's old record, was; `held`, the outline the pass held of it (a
    /// curtain wall and a column are walls here: [`rooms::reads_outline`]).
    fn of(before: &Element, held: Option<Shape>) -> Self {
        if rooms::reads_outline(&before.kind) {
            Was::Wall(held)
        } else if before.kind == construct_rooms::ROOM_KIND {
            Was::Room(construct_rooms::at_of(&before.recipe).ok())
        } else {
            Was::Nothing
        }
    }

    /// How high its outline stood, for a wall that is gone ([`Across`]): `old`, its built row
    /// before, for an outline the pass did not hold.
    fn across_gone(&self, old: Option<&BuiltElement>) -> Across {
        match self {
            Was::Wall(held) => Across::of(held.as_ref(), old),
            Was::Nothing | Was::Room(_) => Across::default(),
        }
    }

    /// How high its outline stood and `element`'s, built now, stands ([`Across`]): `now`, its
    /// outline as the pass holds it now when it bounds rooms (none: not held), and its built rows
    /// before (`old`) and now (`row`), for an outline the pass does not hold.
    fn across(
        &self,
        element: &Element,
        now: Option<&Shape>,
        old: Option<&BuiltElement>,
        row: &BuiltElement,
    ) -> Across {
        let now = if rooms::reads_outline(&element.kind) {
            Across::of(now, Some(row))
        } else {
            Across::default()
        };
        self.across_gone(old).and(now)
    }

    /// Which rooms its going reaches: where its outline was, or where its point was.
    fn gone(&self) -> RoomReach {
        match self {
            Was::Nothing => RoomReach::Other,
            Was::Wall(None) => RoomReach::Walls(Touched::All),
            Was::Wall(Some(before)) => RoomReach::Walls(Touched::of(before)),
            Was::Room(before) => RoomReach::Room(before.iter().copied().collect()),
        }
    }

    /// Which rooms the change from this to `element`, built now, reaches: `now`, its outline as
    /// the pass holds it now when it is a wall (none: not held), and `point`, its point now when
    /// it is a room.
    fn reach(&self, element: &Element, now: Option<&Shape>, point: Option<[i64; 2]>) -> RoomReach {
        let wall = rooms::reads_outline(&element.kind);
        let room = element.kind == construct_rooms::ROOM_KIND;
        match self {
            // A wall become a room, or a room become a wall: every room of its levels.
            Was::Wall(_) if room => RoomReach::Other,
            Was::Room(_) if wall => RoomReach::Other,
            Was::Room(before) => RoomReach::Room(before.iter().copied().chain(point).collect()),
            Was::Nothing if room => RoomReach::Room(point.into_iter().collect()),
            Was::Nothing if wall => now.map_or(RoomReach::Walls(Touched::All), |now| {
                RoomReach::Walls(Touched::of(now))
            }),
            // Was a wall and is one: where it was and where it is, every room when either is not
            // held.
            Was::Wall(before) if wall => match (before, now) {
                (Some(before), Some(now)) => {
                    RoomReach::Walls(Touched::of(before).and(Touched::of(now)))
                }
                _ => RoomReach::Walls(Touched::All),
            },
            // Was a wall and is now no wall or room: as if it had gone.
            Was::Wall(_) => self.gone(),
            Was::Nothing => RoomReach::Other,
        }
    }
}

/// Where the outlines of walls built again were and are now, as rooms read them.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Touched {
    /// No outline: nothing a room reads changed.
    Nothing,
    /// Within this box.
    Within(Box2),
    /// Anywhere on the level: an outline the pass did not hold, or one the room search refuses.
    All,
}

impl Touched {
    /// Where `shape` lies.
    fn of(shape: &Shape) -> Self {
        if shape.bad {
            return Touched::All;
        }
        shape.bounds().map_or(Touched::Nothing, Touched::Within)
    }

    /// Both.
    fn and(self, other: Touched) -> Self {
        match (self, other) {
            (Touched::All, _) | (_, Touched::All) => Touched::All,
            (Touched::Nothing, any) | (any, Touched::Nothing) => any,
            (Touched::Within((a0, a1)), Touched::Within((b0, b1))) => Touched::Within((
                [a0[0].min(b0[0]), a0[1].min(b0[1])],
                [a1[0].max(b1[0]), a1[1].max(b1[1])],
            )),
        }
    }
}

/// Which rooms of a changed element's levels its change can reach.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RoomReach {
    /// It is not a wall or a room: every room of its levels (it has none).
    Other,
    /// A wall, or walls: where their outlines were and are.
    Walls(Touched),
    /// A room, at these points (where it was, where it is).
    Room(Vec<[i64; 2]>),
}

/// How far past a box a room is taken as reached: a millimetre.
const REACHED: i64 = Length::STEPS_PER_MM;

impl RoomReach {
    /// Whether the change can change room `room` of its levels, which the pass holds as `held`
    /// (none: not held): a room whose loop is not held, or that has none, always; else a room
    /// whose loop's box meets where the walls' outlines were or are (a loop changes only where an
    /// outline enters, leaves or moves across its box, or the room's point falls in a wall), and,
    /// for a room changed at `changed`, a room after it in key order whose loop's box holds one of
    /// its points (only a room before another in the same loop makes the other redundant).
    fn takes(&self, room: &Id, changed: &Id, held: Option<&Loop>) -> bool {
        let Some(held) = held else {
            return true;
        };
        match (self, held) {
            (RoomReach::Other | RoomReach::Walls(Touched::All), _)
            | (RoomReach::Walls(_), Loop::Failed(_)) => true,
            (RoomReach::Walls(Touched::Nothing), Loop::Around(_)) => false,
            (RoomReach::Walls(Touched::Within((low, high))), Loop::Around(around)) => {
                let grown = (
                    [
                        low[0].saturating_sub(REACHED),
                        low[1].saturating_sub(REACHED),
                    ],
                    [
                        high[0].saturating_add(REACHED),
                        high[1].saturating_add(REACHED),
                    ],
                );
                boxes_meet(grown, *around)
            }
            (RoomReach::Room(_), Loop::Failed(_)) => room > changed,
            (RoomReach::Room(points), Loop::Around(around)) => {
                room > changed
                    && points
                        .iter()
                        .any(|&point| boxes_meet((point, point), *around))
            }
        }
    }
}

/// What the pass holds now of `element`, just built from `recipe` with its base at `elevation`: a
/// layered wall's outline as a room reads it (set in the plan; a wall hosted on a face, seated
/// where its host puts it, is left unheld), an old box wall's as listed, a free curtain wall's
/// line and a column's ring (set in the plan), each none when it does not bound rooms and each
/// with how high it stands ([`rooms::span_of`]), and a room's loop (set in the plan) and point.
fn held_now(
    walls: &mut Documents,
    document: &Id,
    element: &Element,
    recipe: &Result<Recipe, GeometryError>,
    elevation: Option<Length>,
) -> (Option<Shape>, Option<[i64; 2]>) {
    let Some(plan) = walls.read_plan(document) else {
        return (None, None);
    };
    let bounding = rooms::bounds_rooms(&plan.bounds, &plan.types, element);
    let level = rooms::level_of(element);
    let span = recipe
        .as_ref()
        .ok()
        .and_then(|recipe| rooms::span_of(recipe, elevation));
    if element.kind == rooms::WALL_KIND {
        let seated = matches!(
            hosting::read(element),
            Ok(Some(Hosting::OnFace { .. } | Hosting::InPlan { .. }))
        );
        if crate::arc::is_wall(&element.recipe) && !seated {
            let outline = recipe
                .as_ref()
                .ok()
                .filter(|_| bounding)
                .and_then(|recipe| rooms::joined_outline(recipe, &element.placement));
            plan.outlines.set(&element.id, level, outline, span);
        }
        return (plan.outlines.get(&element.id).cloned(), None);
    }
    if element.kind == construct_curtain::CURTAIN_KIND {
        let line = rooms::curtain_line(element).filter(|_| bounding);
        plan.outlines
            .set_shape(&element.id, level, line, true, span);
        return (plan.outlines.get(&element.id).cloned(), None);
    }
    if element.kind == construct_columns::COLUMN_KIND {
        let ring = recipe
            .as_ref()
            .ok()
            .filter(|_| bounding)
            .and_then(rooms::ring_of);
        plan.outlines
            .set_shape(&element.id, level, ring, false, span);
        return (plan.outlines.get(&element.id).cloned(), None);
    }
    if element.kind == construct_rooms::ROOM_KIND {
        plan.loops
            .insert(element.id.clone(), rooms::loop_of(recipe));
        return (None, construct_rooms::at_of(&element.recipe).ok());
    }
    (None, None)
}

/// Deletes every derived row of a project, and its cursor, in `txn`, reading them there. Every
/// pass writes the cursor, so a pass that commits before `txn` does makes `txn` conflict.
async fn clear<T: Txn>(txn: &mut T, project: &Id) -> Result<(), StoreError> {
    let mut keys = vec![
        Place::Regenerated {
            project: project.clone(),
        }
        .key(),
        Place::ShownVersion {
            project: project.clone(),
        }
        .key(),
        // Written by every chunk of a build of the display index, and by nothing else: a chunk
        // that read built rows before this transaction cleared them cannot commit after it.
        Place::ShownBuild {
            project: project.clone(),
        }
        .key(),
    ];
    for table in list::derived(project) {
        keys.extend(txn.scan(&table).await?.into_iter().map(|(key, _)| key));
    }
    for key in keys {
        txn.delete(key).await?;
    }
    Ok(())
}

/// IDs as a reads row lists them.
fn ids(listed: &[String]) -> Result<Vec<Id>, StoreError> {
    listed.iter().map(|key| id(key)).collect()
}

/// Lists `element` among those hosted on `host` (`hosted` true), or takes it off that list, in
/// `host`'s reads row, kept in key order.
async fn list_hosted<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    host: &Id,
    element: &Id,
    hosted: bool,
) -> Result<(), StoreError> {
    let place = Place::Reads {
        project: project.clone(),
        document: document.clone(),
        element: host.clone(),
    };
    let row: Option<Reads> = read_row(txn, &place.key()).await?;
    let mut row = row.unwrap_or_default();
    let key = element.to_string();
    match (row.hosted.binary_search(&key), hosted) {
        (Err(at), true) => row.hosted.insert(at, key),
        (Ok(at), false) => {
            row.hosted.remove(at);
        }
        _ => return Ok(()),
    }
    if row.is_empty() {
        txn.delete(place.key()).await
    } else {
        txn.put(place.key(), to_row(&row)?).await
    }
}

/// An element hosted on another, as its host is built with it.
struct HostedInput {
    key: String,
    recipe: Recipe,
    at: Placement,
}

/// [`Regenerator::regenerate`] up to the build: the element's old rows taken away and its new ones
/// listed, and what it is built from read, a tile's fill being `filled` where it was worked out
/// ahead ([`Regenerator::tiles_built`]). Done for an element that is gone or has no shape.
#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "one element's derived rows, in the order a reader of them needs, and its plans"
)]
async fn begin<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    element_id: &Id,
    before: Option<&Id>,
    after: Option<&Id>,
    walls: &mut Documents,
    filled: Option<Filled>,
) -> Result<Begun, StoreError> {
    // A wall's outline as a room read it before, if the pass holds it.
    let held = walls
        .read_plan(document)
        .and_then(|plan| plan.outlines.get(element_id).cloned());
    let reads = Place::Reads {
        project: project.clone(),
        document: document.clone(),
        element: element_id.clone(),
    };
    // What is hosted on it is listed by what is hosted, so it stays through its own rebuild.
    let kept: Option<Reads> = read_row(txn, &reads.key()).await?;
    let (hosted, joined_before) = kept
        .map(|kept| (kept.hosted, kept.joins))
        .unwrap_or_default();
    txn.delete(reads.key()).await?;
    let place = Place::Built {
        project: project.clone(),
        document: document.clone(),
        element: element_id.clone(),
    };
    let old: Option<BuiltElement> = read_row(txn, &place.key()).await?;
    if let Some(old) = &old
        && let Some(level) = &old.level
    {
        for cell in area_of(project, document, level, &old.cells, element_id) {
            txn.delete(cell.key()).await?;
        }
    }
    // The display index goes with the row it lists: out here, and in again where the row is
    // written below, so every path out of this function leaves the two in step.
    if let Some(old) = &old {
        display_index::clear(txn, project, document, element_id, old).await?;
    }
    // Records are never deleted, so the old one still says what kind it was. A record with no
    // shape has no built row, so the change's own `before` names it.
    let mut old_host = None;
    let mut was_read = None;
    let mut was_shaft = false;
    let mut was_grid = false;
    // A column or a beam as it stood before: the beams it met had an end within its reach. Kept
    // on the heap, as it is carried to the build's end; so is the reading of the document's plan
    // the beams it met are found in (`Box::pin` below).
    let mut was_member: Option<Box<Element>> = None;
    let mut spaces: Vec<Id> = Vec::new();
    // Nothing stood here before: no outline, no point.
    let mut was = Was::Nothing;
    let mut areas = false;
    if let Some(hash) = old.as_ref().map(|old| &old.input).or(before) {
        let record = kit_store::Place::Record {
            project: project.clone(),
            hash: hash.clone(),
        };
        let before: Option<Element> = read_row(txn, &record.key()).await?;
        let before = before.ok_or_else(|| damaged("an element's old record is missing"))?;
        if let Some(kind) = kind_row(project, document, &before) {
            let key = kind.key();
            txn.delete(key.clone()).await?;
            walls.unlisted(document, &before.id, &key);
        }
        old_host = hosting::host_of(&before);
        was_shaft = is_shaft_record(&before);
        was = Was::of(&before, held);
        areas = rooms::is_area_spatial(&before.kind);
        was_grid = before.kind == construct_grids::GRID_KIND;
        was_member = is_member(&before).then(|| Box::new(before.clone()));
        if rooms::is_spatial(&before.kind)
            && let Some(level) = old.as_ref().and_then(|old| old.level.clone())
        {
            spaces.push(level);
        }
        if !parameters::has_shape(&before) {
            was_read = Some((crate::sites::is_part(&before), before.id));
        }
    }
    let Some(after) = after else {
        txn.delete(place.key()).await?;
        // Whatever read a record that is gone reads what stands in its place now.
        if let Some((site, read)) = was_read {
            let fed = if site {
                Fed::Site(read)
            } else {
                Fed::Read(read)
            };
            return Ok(Begun::Done((None, Some(fed))));
        }
        if let Some(host) = &old_host {
            list_hosted(txn, project, document, host, element_id, false).await?;
        }
        // What is still hosted on it stays listed, so it is cut again if it comes back.
        let rest = Reads {
            hosted: hosted.clone(),
            ..Reads::default()
        };
        if !rest.is_empty() {
            txn.put(reads.key(), to_row(&rest)?).await?;
        }
        let mut hosts: Vec<Id> = old_host.into_iter().collect();
        if was_shaft {
            hosts.extend(of_kind(txn, project, document, construct_slabs::FLOOR_KIND).await?);
        }
        // A column on a grid line that is gone builds again and says so.
        if was_grid {
            hosts.extend(readers_of(txn, project, document, element_id).await?);
        }
        // A beam cut back where it met a column or a beam that is gone runs on to its end.
        if let Some(before) = &was_member {
            let plan = Box::pin(walls.plan(txn, project, document)).await?;
            hosts.extend(crate::beams::meeting(plan, before));
        }
        return Ok(Begun::Done((
            None,
            Some(Fed::Shape {
                hosts,
                hosted: ids(&hosted)?,
                spaces,
                areas,
                joined: ids(&joined_before.into_iter().collect::<Vec<_>>())?,
                reach: was.gone(),
                across: was.across_gone(old.as_ref()),
            }),
        )));
    };

    let record = kit_store::Place::Record {
        project: project.clone(),
        hash: after.clone(),
    };
    let element: Option<Element> = read_row(txn, &record.key()).await?;
    let element = element.ok_or_else(|| damaged("an element's record is missing"))?;
    if let Some(kind) = kind_row(project, document, &element) {
        let key = kind.key();
        txn.put(key.clone(), to_row(&after.as_str())?).await?;
        walls.listed(document, &element, &key);
    }
    if !parameters::has_shape(&element) {
        txn.delete(place.key()).await?;
        let read = element.id.clone();
        let fed = if crate::sites::is_part(&element) {
            Fed::Site(read)
        } else {
            Fed::Read(read)
        };
        return Ok(Begun::Done((None, Some(fed))));
    }
    let new_host = hosting::host_of(&element);
    if let Some(host) = &old_host
        && old_host != new_host
    {
        list_hosted(txn, project, document, host, element_id, false).await?;
    }
    if let Some(host) = &new_host {
        list_hosted(txn, project, document, host, element_id, true).await?;
    }
    let edition = edition_of(txn, project, document).await?;
    let (filled, asked) = match filled {
        Some(Filled { recipe, asked }) => (Some(recipe), Some(asked)),
        None => (None, None),
    };
    let mut inputs = inputs(
        txn, project, document, &edition, &element, &hosted, walls, filled,
    )
    .await?;
    let elevation = stored_length(inputs.placed.elevation.as_ref());
    let (now, point) = held_now(walls, document, &element, &inputs.recipe, elevation);
    let mut records = reads_of(&element);
    // A column reads the grid lines it stands on, from its own recipe, so that it builds
    // again when one is made or moved even if it failed to build before.
    records.extend(crate::columns::grids_read(&element.recipe));
    // A beam reads the grid lines its ends stand on, from its own recipe for the same reason,
    // and once built the grid lines the columns and beams its ends met stand on.
    records.extend(crate::beams::reads(
        &element.recipe,
        inputs.recipe.as_ref().ok(),
    ));
    // A room reads the walls its loop runs along, as its filled recipe names them; a member
    // made from the document's profiles reads them, missing ones too.
    if let Ok(recipe) = &inputs.recipe {
        records.extend(rooms::walls_read(recipe));
        records.extend(crate::profiles::read(recipe));
    }
    // A site's tile reads its site's records round it, filled or not, and every record its
    // fill read or asked for, missing ones too.
    if crate::sites::is_tile(&element.recipe) {
        match inputs.recipe.as_ref() {
            Ok(full) => records.extend(crate::sites::read(&element.recipe, Some(full))),
            Err(_) => records.extend(match asked {
                Some(asked) => crate::sites::refused(&element.recipe, asked),
                None => {
                    crate::sites::refused_reads(
                        txn,
                        project,
                        document,
                        &element.recipe,
                        At::Regenerated,
                    )
                    .await?
                }
            }),
        }
    }
    // A railing on a stair reads the stair and the stair's levels.
    records
        .extend(crate::railings::reads(txn, project, document, &element, At::Regenerated).await?);
    // A stacked wall reads each of its parts' types.
    records.extend(
        crate::stack::fill::reads(txn, project, document, &element, At::Regenerated).await?,
    );
    let row = Reads {
        records,
        host: new_host.as_ref().map(ToString::to_string),
        hosted: hosted.clone(),
        joins: inputs.joins.clone(),
    };
    if !row.is_empty() {
        txn.put(reads.key(), to_row(&row)?).await?;
    }
    if crate::floor_plan::is_floor(&element.recipe) {
        let shafts = shafts_through(txn, project, document, &element, &inputs, walls).await?;
        inputs.hosted = match (inputs.hosted, shafts) {
            (Ok(mut found), Ok(shafts)) => {
                found.extend(shafts);
                Ok(found)
            }
            (Err(e), _) | (_, Err(e)) => Err(e),
        };
    }
    Ok(Begun::Building(Box::new(Pending {
        element_id: element_id.clone(),
        after: after.clone(),
        place,
        old,
        old_host,
        new_host,
        was,
        was_shaft,
        was_grid,
        was_member,
        spaces,
        areas,
        hosted,
        joined_before,
        element,
        edition,
        inputs,
        now,
        point,
    })))
}

/// How far [`begin`] took an element: all the way (its body and what it feeds), or to its build,
/// which [`Regenerator::end`] finishes.
enum Begun {
    Done((Option<Id>, Option<Fed>)),
    Building(Box<Pending>),
}

/// An element read and listed as [`begin`] leaves it, and what [`Regenerator::end`] needs of that.
struct Pending {
    /// Its ID.
    element_id: Id,
    /// The record it is built from.
    after: Id,
    /// Its built row's place.
    place: Place,
    /// Its built row before.
    old: Option<BuiltElement>,
    /// The element it was hosted on.
    old_host: Option<Id>,
    /// The element it is hosted on.
    new_host: Option<Id>,
    /// What it was, for the rooms round it.
    was: Was,
    /// Whether it was a shaft.
    was_shaft: bool,
    /// Whether it was a grid line.
    was_grid: bool,
    /// The column or beam it was, if it was one (job 18.1).
    was_member: Option<Box<Element>>,
    /// The levels whose rooms or areas it was on.
    spaces: Vec<Id>,
    /// Whether it was an area or an area boundary line.
    areas: bool,
    /// What is hosted on it.
    hosted: Vec<String>,
    /// The walls its joints read before.
    joined_before: BTreeSet<String>,
    /// Its record.
    element: Element,
    /// The edition its document records.
    edition: Edition,
    /// What it is built from.
    inputs: Inputs,
    /// What the pass holds now of it, for the rooms round it ([`held_now`]).
    now: Option<Shape>,
    /// A room's point.
    point: Option<[i64; 2]>,
}

/// A site's tile to build: its ID, the records it is built from before and after, and its record's
/// recipe.
struct Tile {
    id: Id,
    before: Option<Id>,
    after: Id,
    recipe: Recipe,
}

/// The tile `element` of `document` to build again from the record its built row names, as
/// [`Regenerator::again`] would; none when it has no built row or is not a site's tile.
async fn tile_again<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Id,
) -> Result<Option<Tile>, StoreError> {
    let place = Place::Built {
        project: project.clone(),
        document: document.clone(),
        element: element.clone(),
    };
    let row: Option<BuiltElement> = read_row(reader, &place.key()).await?;
    let Some(row) = row else { return Ok(None) };
    let record = kit_store::Place::Record {
        project: project.clone(),
        hash: row.input.clone(),
    };
    let record: Option<Element> = read_row(reader, &record.key()).await?;
    let record = record.ok_or_else(|| damaged("an element's old record is missing"))?;
    Ok(crate::sites::is_tile(&record.recipe).then(|| Tile {
        id: element.clone(),
        before: Some(row.input.clone()),
        after: row.input,
        recipe: record.recipe,
    }))
}

/// The run of changes at the start of `changes` that each write a site's tile (none taken away),
/// as tiles to build together; empty when the first does not.
async fn tile_run<R: Reader>(
    reader: &mut R,
    project: &Id,
    changes: &[kit_ops::Change],
) -> Result<Vec<Tile>, StoreError> {
    let mut run = Vec::new();
    for change in changes {
        // A tile's ID is `<site>.t.<i>_<j>` (construct-site's `tile_id`): no other change's
        // record is read here.
        let Some(after) = change
            .after
            .as_ref()
            .filter(|_| change.piece.as_str().contains(".t."))
        else {
            break;
        };
        let record = kit_store::Place::Record {
            project: project.clone(),
            hash: after.clone(),
        };
        let record: Option<Element> = read_row(reader, &record.key()).await?;
        let Some(record) = record.filter(|record| crate::sites::is_tile(&record.recipe)) else {
            break;
        };
        run.push(Tile {
            id: change.piece.clone(),
            before: change.before.clone(),
            after: after.clone(),
            recipe: record.recipe,
        });
    }
    Ok(run)
}

/// What an element is built from: its recipe, the elements hosted on it, where it sits, the
/// level and base height its built row records, and the walls its joints read.
struct Inputs {
    recipe: Result<Recipe, GeometryError>,
    placement: Result<Placement, GeometryError>,
    hosted: Result<Vec<HostedInput>, GeometryError>,
    placed: Placed,
    joins: BTreeSet<String>,
}

/// What `element` is built from, as regeneration has reached: its filled recipe ([`input_of`])
/// with its joints with the walls it meets ([`joins::fill_among`], among the pass's `walls`),
/// where it sits (its own placement, or for an element hosted on a face, read from its host),
/// each element `hosted` lists as hosted on it, and its level. A failure of any is the element's
/// build failure. A tile's fill worked out ahead is `filled` ([`input_of`]).
#[allow(
    clippy::too_many_arguments,
    reason = "the element, what is hosted on it, the pass's plans and a fill worked out ahead"
)]
async fn inputs<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    edition: &Edition,
    element: &Element,
    hosted: &[String],
    walls: &mut Documents,
    filled: Option<Result<Recipe, GeometryError>>,
) -> Result<Inputs, StoreError> {
    let (recipe, placed) = input_of(reader, project, document, element, walls, filled).await?;
    let (mut recipe, joins) = match recipe {
        Ok(recipe) if crate::arc::is_wall(&recipe) => {
            let elevation = stored_length(placed.elevation.as_ref());
            let at = At::Regenerated;
            let plan = walls.plan(reader, project, document).await?;
            let (recipe, read) = joins::fill_among(
                reader,
                project,
                document,
                element,
                &recipe,
                elevation,
                at,
                &plan.walls,
                &mut plan.fills,
                Some(&plan.written),
            )
            .await?;
            (Ok(recipe), read)
        }
        // A free curtain wall's corners with the curtain walls of its level that meet it. Only a
        // free one has corners (a line of its own), so no other reads the plan for them.
        Ok(recipe) if construct_curtain::line_of(&recipe).is_ok() => {
            let elevation = stored_length(placed.elevation.as_ref());
            let plan = walls.plan(reader, project, document).await?;
            let level: Vec<Element> = plan
                .curtains
                .on_level(placed.level.as_ref())
                .cloned()
                .collect();
            let reading = crate::curtain_corners::Reading {
                project,
                document,
                at: At::Regenerated,
            };
            let (recipe, read) =
                crate::curtain_corners::fill(reader, reading, element, recipe, elevation, &level)
                    .await?;
            (Ok(recipe), read)
        }
        other => (other, BTreeSet::new()),
    };
    let (placement, hosted) = match &recipe {
        Ok(own) => (
            placement_of(reader, project, document, edition, element, own, walls).await?,
            hosted_in(
                reader, project, document, edition, element, own, hosted, walls,
            )
            .await?,
        ),
        Err(_) => (Ok((element.placement, None)), Ok(Vec::new())),
    };
    // A hosted element is built as it is seated in its wall: a placed family turned as it stands
    // there, and anything in a wall at an angle with its seat.
    let placement = match placement {
        Ok((at, seated)) => {
            if let Some(seated) = seated {
                recipe = Ok(seated);
            }
            Ok(at)
        }
        Err(e) => Err(e),
    };
    Ok(Inputs {
        recipe,
        placement,
        hosted,
        placed,
        joins,
    })
}

/// The record an element was built from, as its built row names it: what regeneration has
/// reached, in log order.
async fn built_record<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Id,
) -> Result<Option<Element>, StoreError> {
    let place = Place::Built {
        project: project.clone(),
        document: document.clone(),
        element: element.clone(),
    };
    let row: Option<BuiltElement> = read_row(reader, &place.key()).await?;
    let Some(row) = row else { return Ok(None) };
    let record = kit_store::Place::Record {
        project: project.clone(),
        hash: row.input,
    };
    let record: Option<Element> = read_row(reader, &record.key()).await?;
    record
        .ok_or_else(|| damaged("an element's record is missing"))
        .map(Some)
}

/// Where `element`, of the filled recipe `own`, sits: its own placement, or, hosted on a face,
/// its host's placement and its offsets ([`hosting::seat`]), with its recipe as seated there
/// when that differs (a placed family's turn).
async fn placement_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    edition: &Edition,
    element: &Element,
    own: &Recipe,
    walls: &mut Documents,
) -> Result<Result<(Placement, Option<Recipe>), GeometryError>, StoreError> {
    let what = hosting::noun(own);
    let hosting = match hosting::read(element) {
        Ok(Some(hosting @ (Hosting::OnFace { .. } | Hosting::InPlan { .. }))) => hosting,
        Ok(_) => return Ok(standing(element, own)),
        Err(why) => {
            return Ok(Err(GeometryError {
                code: "BadHost".to_owned(),
                message: why,
            }));
        }
    };
    let Some(host) = built_record(reader, project, document, hosting.host()).await? else {
        return Ok(Err(GeometryError {
            code: "HostMissing".to_owned(),
            message: format!(
                "{what} {}: its host {} is not in the model",
                element.id,
                hosting.host()
            ),
        }));
    };
    let host_recipe = match input_of(reader, project, document, &host, walls, None)
        .await?
        .0
    {
        Ok(recipe) => recipe,
        Err(e) => {
            return Ok(Err(GeometryError {
                code: e.code,
                message: format!(
                    "{what} {}: its host {}: {}",
                    element.id, host.name, e.message
                ),
            }));
        }
    };
    Ok(
        hosting::seat(edition, &host, &host_recipe, element, own, &hosting).and_then(
            |(at, seated)| {
                let seated = (seated != *own).then_some(seated);
                Ok((hosting::in_model(host.placement, at)?, seated))
            },
        ),
    )
}

/// Where an element that is hosted on nothing sits: its own placement, and for a placed family
/// its recipe as a builder is handed it, turned as its record says it stands
/// ([`crate::families::Heading`]).
fn standing(element: &Element, own: &Recipe) -> Result<(Placement, Option<Recipe>), GeometryError> {
    if !crate::families::is_instance(own) {
        return Ok((element.placement, None));
    }
    let turn = crate::families::Heading::read(element)
        .and_then(crate::families::Heading::quarter_turn)
        .map_err(|why| GeometryError {
            code: "BadTurn".to_owned(),
            message: format!("family {}: {why}", element.id),
        })?;
    Ok((element.placement, Some(crate::families::turned(own, turn))))
}

/// The elements `listed` as hosted on `host`, of the filled recipe `own`, each with its filled
/// recipe and where it sits in the host's frame, in key order. One that no longer names `host`
/// is passed over; one that cannot be placed is the host's build failure, naming it.
#[allow(
    clippy::too_many_arguments,
    reason = "the host, what is listed on it, and the pass's plans"
)]
async fn hosted_in<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    edition: &Edition,
    host: &Element,
    own: &Recipe,
    listed: &[String],
    walls: &mut Documents,
) -> Result<Result<Vec<HostedInput>, GeometryError>, StoreError> {
    let mut found = Vec::new();
    for key in listed {
        let Some(record) = built_record(reader, project, document, &id(key)?).await? else {
            continue;
        };
        let hosting = match hosting::read(&record) {
            Ok(Some(hosting)) if *hosting.host() == host.id => hosting,
            _ => continue,
        };
        let recipe = match input_of(reader, project, document, &record, walls, None)
            .await?
            .0
        {
            Ok(recipe) => recipe,
            Err(e) => {
                return Ok(Err(GeometryError {
                    code: e.code,
                    message: format!("{} {key}: {}", hosting::noun(&record.recipe), e.message),
                }));
            }
        };
        // A curtain system on its face cuts nothing: its host is handed nothing of it.
        if hosting::cuts_nothing(&recipe) {
            continue;
        }
        // An embedded curtain wall is handed to its host as the opening it cuts.
        let seated = match hosting::cut_of(edition, host, own, &record, &recipe, &hosting) {
            Ok(Some(cut)) => Ok(cut),
            Ok(None) => hosting::seat(edition, host, own, &record, &recipe, &hosting),
            Err(e) => Err(e),
        };
        match seated {
            Ok((at, recipe)) => found.push(HostedInput {
                key: key.clone(),
                recipe,
                at,
            }),
            Err(e) => return Ok(Err(e)),
        }
    }
    Ok(Ok(found))
}

/// The IDs of a document's elements of `kind`, as regeneration has listed them by kind so far.
async fn of_kind<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    kind: &str,
) -> Result<Vec<Id>, StoreError> {
    let Ok(kind) = Id::parse(kind) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for (key, _) in reader.scan(&list::kind(project, document, &kind)).await? {
        if let Some(Place::Kind { element, .. }) = Place::parse(&key) {
            found.push(element);
        }
    }
    Ok(found)
}

/// The elements whose `reads` row lists `changed`, in key order: a grid line that changes builds
/// again the columns that stand on it.
async fn readers_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    changed: &Id,
) -> Result<Vec<Id>, StoreError> {
    let mut found = Vec::new();
    for (key, row) in reader.scan(&list::reads(project, document)).await? {
        let Some(Place::Reads { element, .. }) = Place::parse(&key) else {
            continue;
        };
        let reads: Reads = from_row(&row)?;
        if element != *changed && reads.reads(changed.as_str()) {
            found.push(element);
        }
    }
    Ok(found)
}

/// The columns and beams that read grid line `grid` (one step deep), with the beams whose ends
/// stand at them in the document's plan as the pass holds it (job 18.1).
async fn grid_readers<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    grid: &Id,
    walls: &mut Documents,
) -> Result<Vec<Id>, StoreError> {
    let mut readers = readers_of(txn, project, document, grid).await?;
    let plan = walls.plan(txn, project, document).await?;
    let mut met = Vec::new();
    for reader in &readers {
        let record = plan
            .columns
            .get(reader)
            .or_else(|| plan.framing.beams.get(reader));
        if let Some(record) = record {
            met.extend(crate::beams::meeting(plan, record));
        }
    }
    readers.extend(met);
    Ok(readers)
}

/// The beams whose ends stood within reach of a column or a beam before it was written (`was`)
/// or stand within reach of it now (`element`), in the document's plan as the pass holds it:
/// `None` when it neither was nor is one (job 18.1).
async fn members_met<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    walls: &mut Documents,
    was: Option<Box<Element>>,
    element: &Element,
) -> Result<Option<Vec<Id>>, StoreError> {
    let stood = was.filter(|before| **before != *element);
    if stood.is_none() && !is_member(element) {
        return Ok(None);
    }
    let plan = walls.plan(txn, project, document).await?;
    Ok(Some(
        stood
            .as_deref()
            .into_iter()
            .chain([element])
            .flat_map(|member| crate::beams::meeting(plan, member))
            .collect(),
    ))
}

/// Whether a record is one a beam's end can meet: a column or a beam (job 18.1).
fn is_member(record: &Element) -> bool {
    construct_columns::is_column(record) || construct_beams::is_beam(record)
}

/// A height a built row holds in stored length text.
fn stored_length(text: Option<&String>) -> Option<Length> {
    match ParamValue::from_stored(text?) {
        Some(ParamValue::Length(length)) => Some(length),
        _ => None,
    }
}

/// The shafts of the document that pass wholly through the floor `floor` (its inputs `inputs`),
/// each with its filled recipe and its place in the floor's frame, in key order; a shaft that
/// ends inside the floor's thickness is the floor's build failure, naming it. A shaft that cannot
/// be built (its own built row says why) cuts nothing, and one beside the floor in plan is passed
/// over by the builder.
async fn shafts_through<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    floor: &Element,
    inputs: &Inputs,
    walls: &mut Documents,
) -> Result<Result<Vec<HostedInput>, GeometryError>, StoreError> {
    let (Ok(recipe), Ok(at)) = (&inputs.recipe, &inputs.placement) else {
        return Ok(Ok(Vec::new()));
    };
    let Ok(plan) = crate::floor_plan::FloorPlan::of(recipe) else {
        return Ok(Ok(Vec::new()));
    };
    let top = stored_length(inputs.placed.elevation.as_ref())
        .or_else(|| Length::checked_from_mm(at.z))
        .unwrap_or(Length::from_steps(0));
    let bottom = Length::from_steps(plan.total().unwrap_or(0));
    let Some(bottom) = top.checked_sub(bottom) else {
        return Ok(Ok(Vec::new()));
    };
    let mut found = Vec::new();
    for id in of_kind(reader, project, document, SHAFT_KIND).await? {
        let Some(record) = built_record(reader, project, document, &id).await? else {
            continue;
        };
        let (Ok(own), placed) = input_of(reader, project, document, &record, walls, None).await?
        else {
            continue;
        };
        let (Ok(shaft), Some(base)) = (
            Shaft::of(id.as_str(), &own),
            stored_length(placed.elevation.as_ref()),
        ) else {
            continue;
        };
        let Some(up) = base.checked_add(shaft.height) else {
            continue;
        };
        match reach(base, up, bottom, top) {
            Reach::Misses => {}
            Reach::EndsInside(end) => {
                let refused = construct_openings::OpeningError::EndsInFloor {
                    element: construct_openings::Named::shaft(id.as_str()),
                    floor: format!("floor {}", floor.id),
                    end,
                };
                return Ok(Err(GeometryError {
                    code: refused.code().to_owned(),
                    message: refused.to_string(),
                }));
            }
            Reach::Through => {
                let less = |a: i64, b: i64| {
                    a.checked_sub(b).ok_or_else(|| GeometryError {
                        code: "TooBig".to_owned(),
                        message: format!("shaft {id} is too far from floor {}", floor.id),
                    })
                };
                let place = match (
                    less(record.placement.x, at.x),
                    less(record.placement.y, at.y),
                ) {
                    (Ok(x), Ok(y)) => Placement { x, y, z: 0 },
                    (Err(e), _) | (_, Err(e)) => return Ok(Err(e)),
                };
                found.push(HostedInput {
                    key: id.to_string(),
                    recipe: own,
                    at: place,
                });
            }
        }
    }
    Ok(Ok(found))
}

/// Every record an element's shape or place reads, by ID: the parameter table and its type when
/// its recipe names a parameter or reads its wall type's layers ([`parameters::reads_records`]),
/// and its levels ([`levels::levels_read`]). Its `reads` row; a room's adds the walls its loop
/// runs along ([`rooms::walls_read`]), once its recipe is filled.
fn reads_of(element: &Element) -> BTreeSet<String> {
    let mut read: BTreeSet<String> = levels::levels_read(element)
        .into_iter()
        .map(|id| id.to_string())
        .collect();
    if parameters::reads_records(&element.recipe) {
        read.insert(parameters::TABLE_ID.to_owned());
        if let Some(type_id) = parameters::type_of(element) {
            read.insert(type_id.to_string());
        }
    }
    // A placed family of a family in the document is built from the family's record.
    if let Some(family) = crate::families::in_document(&element.recipe) {
        read.insert(family.to_string());
    }
    read
}

/// Where a built row says an element stands: the level its cells are under, and its base height
/// in stored length text.
struct Placed {
    level: Option<Id>,
    elevation: Option<String>,
}

/// What an element is built from and where it stands, as of how far regeneration has got: its
/// recipe with every argument that names a parameter or a tie filled, and its level and base
/// height. A failure to read its levels is its shape's failure; its level is then still the one
/// its tie names, where that can be read. A recipe worked out ahead (a site's tile filled with
/// others, [`crate::sites::filled_together`]) is `filled`, as [`recipe_of`] would give it.
async fn input_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    walls: &mut Documents,
    filled: Option<Result<Recipe, GeometryError>>,
) -> Result<(Result<Recipe, GeometryError>, Placed), StoreError> {
    let at = parameters::At::Regenerated;
    let placed = levels::placed(reader, project, document, element, at).await?;
    let recipe = match filled {
        Some(recipe) => recipe,
        None => recipe_of(reader, project, document, element).await?,
    };
    Ok(match placed {
        Ok(placed) => {
            let recipe = recipe
                .and_then(|recipe| levels::filled(&recipe, &placed))
                // A stair is laid out from the rise its levels give it.
                .and_then(|recipe| crate::stairs::filled(&recipe));
            // A railing is laid out along its path or the stair it follows.
            let recipe = match recipe {
                Ok(recipe) => {
                    crate::railings::filled(
                        reader,
                        project,
                        document,
                        recipe,
                        placed.elevation,
                        At::Regenerated,
                    )
                    .await?
                }
                Err(e) => Err(e),
            };
            // A room's loop is found from the walls of its level once its height is read. A beam's
            // line is worked out here too, in an arm of its own (neither rooms nor columns change a
            // beam's recipe): asking for `element` and `walls` in this match alone, and awaiting
            // its own future on the heap, keeps this future, which every pass awaits, the size it
            // was without beams.
            let recipe = match recipe {
                Ok(recipe) if construct_beams::is_beam_recipe(&recipe) => {
                    Box::pin(beam_finished(
                        reader,
                        project,
                        document,
                        element,
                        walls,
                        recipe,
                        placed.elevation,
                        at,
                    ))
                    .await?
                }
                Ok(recipe) if construct_rooms::reads_walls(&recipe) => {
                    let plan = walls.plan(reader, project, document).await?;
                    rooms::filled_among(
                        reader,
                        project,
                        document,
                        element,
                        recipe,
                        placed.level.as_ref(),
                        plan,
                    )
                    .await?
                }
                Ok(recipe) => {
                    rooms::filled(
                        reader,
                        project,
                        document,
                        element,
                        recipe,
                        placed.level.as_ref(),
                        walls.bounds(),
                    )
                    .await?
                }
                Err(e) => Err(e),
            };
            // A column's ring is worked out from its section and the grid lines it stands on once
            // its height is read.
            let recipe = match recipe {
                Ok(recipe) => {
                    crate::columns::finished(reader, project, document, recipe, at).await?
                }
                Err(e) => Err(e),
            };
            let elevation = placed.stored_elevation();
            (
                recipe,
                Placed {
                    level: placed.level,
                    elevation,
                },
            )
        }
        Err(why) => {
            let level = construct_levels::base_of(element)
                .ok()
                .flatten()
                .map(|tie| tie.level);
            (
                Err(why),
                Placed {
                    level,
                    elevation: None,
                },
            )
        }
    })
}

/// The recipe an element is built from: its own, with every argument that names a parameter
/// filled as the document stood when regeneration reached it ([`parameters::recipe_at`]).
async fn recipe_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    parameters::recipe_at(reader, project, document, element, At::Regenerated).await
}

/// A beam's recipe once its height is read: its line worked out from its section and the grid
/// lines its ends stand on, and cut back where its ends meet the columns and beams of the
/// document's plan as this pass holds it ([`crate::beams::finished`]). Its own future, which
/// [`input_of`] keeps on the heap.
#[allow(
    clippy::too_many_arguments,
    reason = "finished's arguments, with the pass's plans in place of the plan read from them"
)]
async fn beam_finished<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    element: &Element,
    walls: &mut Documents,
    recipe: Recipe,
    elevation: Option<Length>,
    at: At,
) -> Result<Result<Recipe, GeometryError>, StoreError> {
    let plan = walls.plan(reader, project, document).await?;
    crate::beams::finished(
        reader,
        project,
        document,
        &element.id,
        recipe,
        elevation,
        plan,
        at,
    )
    .await
}

/// The edition a document records.
async fn edition_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Edition, StoreError> {
    let place = Place::Model {
        project: project.clone(),
        model: document.clone(),
    };
    let model: Option<Model> = read_row(reader, &place.key()).await?;
    Ok(model
        .ok_or_else(|| damaged("an element's document is missing"))?
        .edition)
}

/// Where an element is listed by its kind. Every element is, built or not; a kind that isn't a
/// plain name (letters, digits, `.`, `_` and `-`) can't be part of a key, so it isn't listed.
/// The plan index rows of an element in `cells` on `level`.
fn area_of<'a>(
    project: &'a Id,
    document: &'a Id,
    level: &'a Id,
    cells: &'a [(i64, i64)],
    element: &'a Id,
) -> impl Iterator<Item = Place> + 'a {
    cells.iter().map(move |&(x, y)| Place::Area {
        project: project.clone(),
        document: document.clone(),
        level: level.clone(),
        x,
        y,
        element: element.clone(),
    })
}

fn kind_row(project: &Id, document: &Id, element: &Element) -> Option<Place> {
    Some(Place::Kind {
        project: project.clone(),
        document: document.clone(),
        kind: Id::parse(&element.kind).ok()?,
        element: element.id.clone(),
    })
}

/// The cells a shape placed at `at` touches, unless there are too many.
fn occupied(at: Placement, built: &Built) -> Option<Vec<(i64, i64)>> {
    let (x0, y0) = (
        at.x.saturating_add(built.bounds.min[0]),
        at.y.saturating_add(built.bounds.min[1]),
    );
    let (x1, y1) = (
        at.x.saturating_add(built.bounds.max[0]),
        at.y.saturating_add(built.bounds.max[1]),
    );
    let across = |a: i64, b: i64| {
        b.div_euclid(CELL_MM)
            .saturating_sub(a.div_euclid(CELL_MM))
            .saturating_add(1)
    };
    (across(x0, x1).saturating_mul(across(y0, y1)) <= MOST_CELLS)
        .then(|| cells_between(x0, y0, x1, y1))
}

/// What `inputs` build into on `geometry`, for the edition `wanted`: its built shape and the plan
/// cells it covers, or why it did not build. Any thread may call it ([`Regenerator::tiles_built`]).
fn build(
    geometry: &dyn Geometry,
    wanted: &Edition,
    inputs: &Inputs,
) -> Result<(Built, Vec<(i64, i64)>), GeometryError> {
    if *wanted != geometry.edition() {
        return Err(GeometryError {
            code: "EditionUnavailable".to_owned(),
            message: format!(
                "this server can't build {} {}",
                wanted.engine, wanted.version
            ),
        });
    }
    let recipe = inputs.recipe.as_ref().map_err(Clone::clone)?;
    let placement = *inputs.placement.as_ref().map_err(Clone::clone)?;
    let hosted = inputs.hosted.as_ref().map_err(Clone::clone)?;
    let built = if hosted.is_empty() {
        geometry.build(recipe)?
    } else {
        let hosted: Vec<Hosted<'_>> = hosted
            .iter()
            .map(|h| Hosted {
                key: &h.key,
                recipe: &h.recipe,
                at: h.at,
            })
            .collect();
        geometry.build_hosting(recipe, &hosted)?
    };
    let cells = occupied(placement, &built).ok_or_else(|| GeometryError {
        code: "TooBig".to_owned(),
        message: format!("an element may cover {MOST_CELLS} cells at most"),
    })?;
    Ok((built, cells))
}

#[cfg(test)]
mod tests {
    //! What [`inputs`] reads (job 14.1c, review 2): an element that is neither a wall nor a free
    //! curtain wall reads no plan of its document, which only those read. Before, every recipe that
    //! was not a wall's read it, through the curtain walls' branch.

    use super::*;
    use kit_store::memory::Memory;
    use kit_store::{Key, Pair, Prefix};

    /// A reader counting the calls made through it.
    struct Counted<'a, R> {
        reader: &'a mut R,
        reads: usize,
    }

    impl<R: Reader> Reader for Counted<'_, R> {
        async fn get(&mut self, key: &Key) -> Result<Option<Vec<u8>>, StoreError> {
            self.reads = self.reads.saturating_add(1);
            self.reader.get(key).await
        }

        async fn scan(&mut self, prefix: &Prefix) -> Result<Vec<Pair>, StoreError> {
            self.reads = self.reads.saturating_add(1);
            self.reader.scan(prefix).await
        }

        async fn scan_between(&mut self, from: &Key, to: &Key) -> Result<Vec<Pair>, StoreError> {
            self.reads = self.reads.saturating_add(1);
            self.reader.scan_between(from, to).await
        }
    }

    /// The reads [`inputs`] makes for `element` with `walls`, and what it gives.
    async fn counted<R: Reader>(
        reader: &mut R,
        element: &Element,
        walls: &mut Documents,
    ) -> Result<(usize, Inputs), StoreError> {
        let (project, document) = (&element.document, &element.document);
        let edition = crate::stand_in::Boxes.edition();
        let mut counted = Counted { reader, reads: 0 };
        let got = inputs(
            &mut counted,
            project,
            document,
            &edition,
            element,
            &[],
            walls,
            None,
        )
        .await?;
        Ok((counted.reads, got))
    }

    /// A record of `kind` built from `recipe`, on no level.
    fn record(id: &str, kind: &str, recipe: Recipe) -> Result<Element, StoreError> {
        let parse = |text: &str| Id::parse(text).map_err(|e| StoreError::Damaged(e.to_string()));
        Ok(Element {
            id: parse(id)?,
            document: parse("doc")?,
            kind: kind.to_owned(),
            name: id.to_owned(),
            level: 0,
            placement: Placement { x: 0, y: 0, z: 0 },
            recipe,
            props: BTreeMap::new(),
            references: Vec::new(),
        })
    }

    /// A box, and a curtain wall embedded in no wall yet (its line is its host's), each filled with
    /// its type's grid and parts so it reads no record, read with no plan of the document and then
    /// with it already read: neither reads it, and each reads as much either way. A free curtain
    /// wall reads it. Before, the embedded one read it too.
    #[tokio::test]
    async fn an_element_with_no_line_of_walls_reads_no_plan() -> Result<(), StoreError> {
        let store = Memory::default();
        let mut snapshot = store.snapshot().await?;
        let damaged = |e: construct_curtain::CurtainError| StoreError::Damaged(e.to_string());
        let length = |mm: i64| Length::from_steps(mm.saturating_mul(Length::STEPS_PER_MM));
        let defaults = construct_curtain::default_curtains().map_err(damaged)?;
        let spec = &defaults
            .first()
            .ok_or_else(|| StoreError::Damaged("no default curtain wall type".to_owned()))?
            .spec;
        let none = construct_curtain::Edits::new();
        let embedded = construct_curtain::embedded_recipe(length(4000), length(3000), &none)
            .and_then(|own| construct_curtain::filled(&own, spec))
            .map_err(damaged)?;
        let height = serde_json::json!(ParamValue::Length(length(3000)).stored());
        let line = [[length(0), length(0)], [length(4000), length(0)]];
        let free = construct_curtain::curtain_recipe(line[0], line[1], height, &none)
            .and_then(|own| construct_curtain::filled(&own, spec))
            .map_err(damaged)?;
        let free = record("CW-F", construct_curtain::CURTAIN_KIND, free)?;
        for element in [
            record("B-1", "box", Recipe::construct("box", BTreeMap::new()))?,
            record("CW-E", construct_curtain::CURTAIN_KIND, embedded)?,
        ] {
            let document = element.document.clone();
            let mut walls = Documents::new(Bounds::NONE);
            let (alone, got) = counted(&mut snapshot, &element, &mut walls).await?;
            assert!(got.recipe.is_ok(), "{}", element.id);
            assert!(walls.read_plan(&document).is_none(), "{}", element.id);
            walls.plan(&mut snapshot, &document, &document).await?;
            let (planned, _) = counted(&mut snapshot, &element, &mut walls).await?;
            assert_eq!(alone, planned, "{}", element.id);
        }
        let mut walls = Documents::new(Bounds::NONE);
        let (_, got) = counted(&mut snapshot, &free, &mut walls).await?;
        assert!(got.recipe.is_ok());
        assert!(walls.read_plan(&free.document).is_some());
        Ok(())
    }
}
