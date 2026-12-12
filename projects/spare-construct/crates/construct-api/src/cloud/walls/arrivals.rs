//! When each wall end came to where it is (job 28.1, piece A259): the stamp a corner's join reads
//! to make the wall that was there first run through, as the other program does (read in its
//! 2027, 12 Dec 2026: a wall drawn or moved to another's end butts it, the other's layers running
//! through; construct-walls' `Joining::arrived`).
//!
//! Every command's changes pass through [`stamp`] before they are kept
//! ([`crate::cloud::ProjectCommands`]), whichever tool made them, so no tool has to remember it:
//! a layered wall drawn anew has both ends stamped; a wall end that moved has that end stamped,
//! unless the end of another wall moved with it in the same entry, from the same point to the
//! same point (a joint carried along: a wall moved with its neighbours' ends following, or a
//! joined end dragged with the joint), which keeps both ends' arrivals as they were, or another
//! wall's end left the point it came to in the same entry (a joint handed on: the far end of a
//! wall split, now the new piece's, keeps the arrival the command gave it). An undo or a
//! redo puts records back as they were, arrivals and all, and is not stamped. The stamp is the
//! entry's number in the project's log, the same on every run of the log.

use crate::cloud::elements::write_record;
use crate::cloud::undo::record_of;
use construct_model::element::Element;
use construct_regen::wall_plan;
use construct_walls::{JOINING, Joining};
use kit_core::Id;
use kit_ops::Change;
use kit_store::{Place, StoreError, Txn, to_row};

/// One wall end that came somewhere in the entry: which change, which end, and where it was (none
/// for a wall new in the entry) and is, in the model's grid steps.
struct Came {
    at: usize,
    end: usize,
    from: Option<[i64; 2]>,
    to: [i64; 2],
}

/// A layered wall's two ends in the model's grid steps; `None` for any other record.
fn ends(record: &Element) -> Option<[[i64; 2]; 2]> {
    let (start, end) = wall_plan::line_of(&record.recipe)?;
    let p = &record.placement;
    let at = |q: [i64; 2]| Some([q[0].checked_add(p.x)?, q[1].checked_add(p.y)?]);
    Some([at(start)?, at(end)?])
}

/// Stamps entry `entry`'s `changes` as the module header says, writing each wall it stamps again
/// and pointing its change at the stamped record.
///
/// # Errors
/// A store error, or a record a change names missing.
pub(crate) async fn stamp<T: Txn>(
    txn: &mut T,
    project: &Id,
    entry: u64,
    changes: &mut [Change],
) -> Result<(), StoreError> {
    let mut walls = Vec::new();
    let mut came = Vec::new();
    for (at, change) in changes.iter().enumerate() {
        let Some(after) = record_of(txn, project, change.after.as_ref()).await? else {
            continue;
        };
        let Some(now) = ends(&after) else {
            continue;
        };
        let was = record_of(txn, project, change.before.as_ref())
            .await?
            .and_then(|before| ends(&before));
        for (end, &to) in now.iter().enumerate() {
            let from = was.and_then(|w| w.get(end).copied());
            if from != Some(to) {
                came.push(Came { at, end, from, to });
            }
        }
        walls.push((at, after));
    }
    for (at, after) in walls {
        let mut stamped = [false; 2];
        for c in came.iter().filter(|c| c.at == at) {
            let carried = came.iter().any(|o| {
                o.at != c.at
                    && ((c.from.is_some() && o.from == c.from && o.to == c.to)
                        || (o.from == Some(c.to) && o.to != c.to))
            });
            if let Some(slot) = stamped.get_mut(c.end) {
                *slot = !carried;
            }
        }
        if stamped == [false; 2] {
            continue;
        }
        // A joining that does not read is the command's to refuse, not this.
        let Ok(mut joining) = Joining::from_json(after.recipe.args.get(JOINING)) else {
            continue;
        };
        for (slot, &now) in joining.arrived.iter_mut().zip(&stamped) {
            if now {
                *slot = entry;
            }
        }
        let mut record = after;
        match joining.to_json() {
            Some(value) => record.recipe.args.insert(JOINING.to_owned(), value),
            None => record.recipe.args.remove(JOINING),
        };
        let hash = write_record(txn, project, &record).await?;
        let pointer = Place::Piece {
            project: project.clone(),
            document: record.document.clone(),
            piece: record.id.clone(),
        };
        txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
        if let Some(change) = changes.get_mut(at) {
            change.after = Some(hash);
        }
    }
    Ok(())
}
