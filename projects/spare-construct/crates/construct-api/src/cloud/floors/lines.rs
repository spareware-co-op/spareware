//! A floor's outline sent as sketch mode's loose lines (piece A244; construct-standard
//! 04-floors-ceilings-roofs, "Sketch mode"): `lines` on `floor.create` and `floor.boundary`, in
//! place of `boundary`, each `{"id":"<line ID>","from":[x, y],"to":[x, y]}` with typed text, in
//! any order and either way round. construct-slabs makes them the outer loop and its holes
//! ([`construct_slabs::lines::loops`]), each edge named by its line's ID; a sketch that makes
//! none is refused in the other program's own words alone ("Lines must be in closed loops. The
//! highlighted lines are open on one end.", and the rest), as its error box shows them. The page
//! finds the lines to highlight by the same function, run in the browser.

use super::{area, length};
use construct_slabs::lines::{SketchLine, loops};
use construct_slabs::{Boundary, Point};
use kit_core::Id;
use serde::Deserialize;

/// One line of a sketch as a person sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LineArgs {
    /// Its permanent ID, which names the floor's side face along it.
    id: String,
    /// One end: typed text.
    from: [String; 2],
    /// The other end: typed text.
    to: [String; 2],
}

/// A point of typed text, in grid steps.
fn point([x, y]: &[String; 2]) -> Result<Point, String> {
    Ok(Point {
        x: length(x)?.steps(),
        y: length(y)?.steps(),
    })
}

/// The floor `name`'s boundary from its sketch's lines, or why not.
pub(super) fn boundary(sent: &[LineArgs], name: &str) -> Result<Boundary, String> {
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
