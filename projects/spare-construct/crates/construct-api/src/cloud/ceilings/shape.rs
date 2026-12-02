//! The commands that shape-edit a ceiling's top face (piece A121, CON-A4-F4): points with heights,
//! split lines, an edge raised or lowered, a wall picked as a support, and a reset:
//! `ceiling.shape.point`, `.height`, `.edge`, `.split`, `.support`, `.remove` and `.reset`, which
//! make a sloped or warped ceiling. Their arguments, what each writes and how a refusal reads are
//! the shared module's ([`crate::cloud::slab_shape`], as a floor's are); this file is what makes
//! them a ceiling's: its command names, how a ceiling record is read as a shape, taken new edits
//! and written.
//!
//! A point's height is how far the ceiling is raised (above zero) or lowered (below) there, from
//! where its tie puts it: every layer follows the top, so the exposed face a person sees from the
//! room moves with it. The ceiling's grid is kept as it is and its tiles are counted in plan.

use super::{Answer, Run, buildable};
use crate::cloud::slab_shape::{self, Slab};
use construct_model::element::Element;
use construct_slabs::{Edits, Shape, ceiling_shape_of, is_ceiling, with_ceiling_top};
use kit_store::Txn;

/// Every command here.
pub const COMMANDS: [&str; 7] = [
    "ceiling.shape.point",
    "ceiling.shape.height",
    "ceiling.shape.edge",
    "ceiling.shape.split",
    "ceiling.shape.support",
    "ceiling.shape.remove",
    "ceiling.shape.reset",
];

/// A ceiling, as a slab whose top is shape-edited.
struct Ceiling;

impl Slab for Ceiling {
    const NAME: &'static str = "ceiling";

    fn of_kind(found: Element) -> Result<Element, String> {
        if is_ceiling(&found) {
            Ok(found)
        } else {
            Err(format!("{} is not a ceiling.", found.name))
        }
    }

    fn shape(record: &Element) -> Result<Shape, String> {
        ceiling_shape_of(&record.recipe).map_err(|e| e.in_words(Self::NAME))
    }

    fn with_top(record: Element, edits: Option<Edits>) -> Result<Element, String> {
        with_ceiling_top(record, edits).map_err(|e| e.in_words(Self::NAME))
    }

    async fn put<T: Txn>(run: &mut Run<'_, T>, record: Element) -> Answer {
        if let Err(refusal) = buildable(run, &record).await? {
            return Ok(Err(refusal));
        }
        run.put_claimed(&record).await
    }
}

/// Runs one of these commands.
pub(super) async fn apply<T: Txn>(run: &mut Run<'_, T>) -> Answer {
    slab_shape::apply::<T, Ceiling>(run).await
}
