//! An outline sent as sketch mode's loose lines (pieces A244 and A245; construct-standard
//! 04-floors-ceilings-roofs, "Sketch mode"): `lines` on `floor.create`, `floor.boundary`,
//! `ceiling.create` and `ceiling.boundary`, in place of `boundary`, each
//! `{"id":"<line ID>","from":[x, y],"to":[x, y]}` with typed text, in any order and either way
//! round. construct-slabs makes them the outer loop and its holes
//! ([`construct_slabs::lines::loops`]), each edge named by its line's ID; a sketch that makes
//! none is refused in the other program's own words alone ("Lines must be in closed loops. The
//! highlighted lines are open on one end.", and the rest), as its error box shows them. The page
//! finds the lines to highlight by the same function, run in the browser. Each element whose
//! outline is sketched takes `lines` here, so every sketch is read the one way.
//!
//! A line picked from a wall (Pick Walls) may carry its tie (piece A173): `"wall":{"element":<the
//! wall's ID>,"exterior":bool,"core":bool,"offset":<typed length>}`, its side, its face (the
//! core's, Extend into wall, or the finish face) and its offset into the slab, as the other
//! program's picked lines carry "Wall offset" and "Extend into wall (to core)" (read 12 Dec 2026).
//! [`ties`] reads them; the command keeps a tie only while its line lies on that face
//! (`crate::cloud::ties::still_on`).

use crate::cloud::floors::length;
use construct_slabs::lines::{SketchLine, loops};
use construct_slabs::{Boundary, Point, Ties, WallTie, area};
use kit_core::Id;
use serde::Deserialize;

/// One line of a sketch as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LineArgs {
    /// Its permanent ID, which names the floor's side face along it.
    id: String,
    /// One end: typed text.
    from: [String; 2],
    /// The other end: typed text.
    to: [String; 2],
    /// The wall it was picked from, when it is tied to it.
    #[serde(default)]
    wall: Option<TieArgs>,
}

/// A line's tie to a wall as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TieArgs {
    /// The wall's ID.
    element: String,
    /// On the wall's exterior side, else its interior.
    exterior: bool,
    /// On the core's face there (Extend into wall), else the finish face.
    core: bool,
    /// How far from that face into the slab: typed text.
    offset: String,
}

/// A point of typed text, in grid steps.
fn point([x, y]: &[String; 2]) -> Result<Point, String> {
    Ok(Point {
        x: length(x)?.steps(),
        y: length(y)?.steps(),
    })
}

/// The ties the lines carry, each keyed by its line's ID (which names its edge), or why not.
pub(crate) fn ties(sent: &[LineArgs]) -> Result<Ties, String> {
    let mut ties = Ties::new();
    for line in sent {
        let Some(tie) = &line.wall else {
            continue;
        };
        let edge = Id::parse(&line.id).map_err(|e| format!("Line {:?}: {e}", line.id))?;
        let wall =
            Id::parse(&tie.element).map_err(|e| format!("Line {:?}'s wall: {e}", line.id))?;
        ties.insert(
            edge,
            WallTie {
                wall,
                exterior: tie.exterior,
                core: tie.core,
                offset: length(&tie.offset)?,
            },
        );
    }
    Ok(ties)
}

/// The boundary of `name` (a floor or a ceiling) from its sketch's lines, or why not.
pub(crate) fn boundary(sent: &[LineArgs], name: &str) -> Result<Boundary, String> {
    let mut lines = Vec::with_capacity(sent.len());
    for line in sent {
        let id = Id::parse(&line.id).map_err(|e| format!("Line {:?}: {e}", line.id))?;
        lines.push(SketchLine {
            id,
            from: point(&line.from)?,
            to: point(&line.to)?,
        });
    }
    let (outer, holes) = loops(&lines).map_err(|fault| fault.to_string())?;
    Boundary::from_corners(&outer, &holes)
        .and_then(|b| area(&b).map(|_| b))
        .map_err(|e| format!("{name}'s boundary: {e}"))
}
