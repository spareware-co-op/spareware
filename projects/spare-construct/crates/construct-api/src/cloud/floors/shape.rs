//! The commands that shape-edit a floor's top face (job 14.15, CON-A4-F4): points with heights,
//! split lines, an edge raised or lowered (piece A121), a wall picked as a support, and a reset:
//! `floor.shape.point`, `.height`, `.edge`, `.split`, `.support`, `.remove` and `.reset`. Their
//! arguments, what each writes and how a refusal reads are the shared module's
//! ([`crate::cloud::slab_shape`], where a ceiling's and a flat roof's are too, piece A121); this
//! file is what makes them a floor's: its command names, how a floor record is read as a
//! shape, taken new edits and written (it is refused by name when it slopes by an arrow or has
//! slab edges, and when an opening or a shaft would cut it, as [`super::put_floor`] says).

use super::{Answer, Run, put_floor};
use crate::cloud::slab_shape::{self, Slab};
use construct_model::element::Element;
use construct_slabs::{Edits, Shape, is_floor, shape_of, with_top};
use kit_store::Txn;

/// Every command here.
pub const COMMANDS: [&str; 7] = [
    "floor.shape.point",
    "floor.shape.height",
    "floor.shape.edge",
    "floor.shape.split",
    "floor.shape.support",
    "floor.shape.remove",
    "floor.shape.reset",
];

/// A floor, as a slab whose top is shape-edited.
struct Floor;

impl Slab for Floor {
    const NAME: &'static str = "floor";

    fn of_kind(found: Element) -> Result<Element, String> {
        if is_floor(&found) {
            Ok(found)
        } else {
            Err(format!("{} is not a floor.", found.name))
        }
    }

    fn shape(record: &Element) -> Result<Shape, String> {
        shape_of(&record.recipe).map_err(|e| e.to_string())
    }

    fn with_top(record: Element, edits: Option<Edits>) -> Result<Element, String> {
        with_top(record, edits).map_err(|e| e.in_words(Self::NAME))
    }

    async fn put<T: Txn>(run: &mut Run<'_, T>, record: Element) -> Answer {
        let name = record.name.clone();
        put_floor(run, Ok(record), "shape", &name).await
    }
}

/// Runs one of these commands.
pub(super) async fn apply<T: Txn>(run: &mut Run<'_, T>) -> Answer {
    slab_shape::apply::<T, Floor>(run).await
}
