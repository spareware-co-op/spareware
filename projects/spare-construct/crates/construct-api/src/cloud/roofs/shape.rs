//! The commands that shape-edit a flat roof's top face (piece A121, CON-A4-F4): points with
//! heights, split lines, an edge raised or lowered, a wall picked as a support, and a reset:
//! `roof.shape.point`, `.height`, `.edge`, `.split`, `.support`, `.remove` and `.reset`, which give
//! a flat roof its falls to outlets. Their arguments, what each writes and how a refusal reads are
//! the shared module's ([`crate::cloud::slab_shape`], as a floor's are); this file is what makes
//! them a roof's: its command names, how a roof record is read as a shape (its eaves outline,
//! overhangs included, with its edits), taken new edits and written.
//!
//! A point's height is from the roof's plain top face (its base plus its type's total thickness),
//! above zero raised, below lowered; every layer follows the top. A roof that rises from an edge
//! at a pitch is refused by name, in construct-roofs' words: one or the other.

use super::{Answer, Run, put_roof};
use crate::cloud::slab_shape::{self, Slab};
use construct_model::element::Element;
use construct_roofs::{is_roof, roof_of, slab_shape as roof_shape, with_top};
use construct_slabs::{Edits, Shape};
use kit_store::Txn;

/// Every command here.
pub const COMMANDS: [&str; 7] = [
    "roof.shape.point",
    "roof.shape.height",
    "roof.shape.edge",
    "roof.shape.split",
    "roof.shape.support",
    "roof.shape.remove",
    "roof.shape.reset",
];

/// A roof, as a slab whose top is shape-edited.
struct Roof;

impl Slab for Roof {
    const NAME: &'static str = "roof";

    fn of_kind(found: Element) -> Result<Element, String> {
        if is_roof(&found) {
            Ok(found)
        } else {
            Err(format!("{} is not a roof.", found.name))
        }
    }

    fn shape(record: &Element) -> Result<Shape, String> {
        roof_of(&record.recipe)
            .and_then(|roof| roof_shape(&roof))
            .map_err(|e| e.to_string())
    }

    fn with_top(record: Element, edits: Option<Edits>) -> Result<Element, String> {
        with_top(record, edits).map_err(|e| e.to_string())
    }

    async fn put<T: Txn>(run: &mut Run<'_, T>, record: Element) -> Answer {
        put_roof(run, &record).await
    }
}

/// Runs one of these commands.
pub(super) async fn apply<T: Txn>(run: &mut Run<'_, T>) -> Answer {
    slab_shape::apply::<T, Roof>(run).await
}
