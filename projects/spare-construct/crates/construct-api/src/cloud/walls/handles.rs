//! The commands a selected wall's handles send (plan job 25.5, piece A153): its end dots and its
//! flip arrows on the page. Each drag of an end, and each flip, is one entry, so one undo takes it
//! back ([`crate::cloud::undo`]).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `wall.ends` | `element`; `start`, `end` or both (left out, kept) | The wall (layered or stacked) with its ends where they are sent; every straight wall that ends on a moved end, that end moved with it, so a corner or a chain stays joined; and each element hosted on a face of a wall whose start moved, kept the same distance from the end that stayed (construct-modify's `ends`) |
//! | `wall.drag` | `element`; `by`, the pull `[x, y]` as typed text | The straight wall moved square to its line by the part of `by` across it, as the other program moves a wall dragged by its body (piece A240, construct-modify's `drag`); every straight wall with an end on its ends, that end moved with it; every straight wall abutting it at a T, its end moved along its own line onto the new line; what each hosts kept from its wall's end that stayed |
//! | `wall.flip` | `element` | The layered wall flipped about its location line: its `wall.flipped` turned over, so its exterior is on the other side; and each element hosted on one of its faces, seated on that face where it now is (construct-modify's `flip`) |
//!
//! `start` and `end` are points of the model's plan, `[x, y]` as typed text (`["6 m", "0"]`), as
//! `wall.draw` takes them. Both commands write as the modify commands write
//! ([`crate::cloud::modify`]'s `apply_planned`): another person's claim on any record rewritten
//! refuses it; every record written is claimed and read by the builders' own readers; every curtain
//! system on a wall must still build; and every wall rewritten is asked whether what it hosts still
//! fits it, by the kernel builder's rules, so a door left past a wall's new end is refused in its
//! words. Refused besides, in construct-modify's words: a record that is not a straight wall, and
//! a curved wall that ends on a moved end (a curved wall's end handles, a stacked wall's flip and
//! every wall's shape handles are later parts of job 25.5); ends that do not move; a wall left with
//! no length; a point past the model's limit; a flip of anything but a layered wall.

use super::{Answer, Args, Run, need, point, steps_of, why};
use crate::cloud::modify::apply_planned;
use construct_modify::{drag, ends, flip};
use kit_store::Txn;

/// The command an end dot sends when it is let go.
pub(super) const ENDS: &str = "wall.ends";
/// The command a selected wall sends when it is dragged by its body.
pub(super) const DRAG: &str = "wall.drag";
/// The command the flip arrows, and Space, send.
pub(super) const FLIP: &str = "wall.flip";

/// Moves a wall's ends (this module's header).
pub(super) async fn move_ends<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let sent = (|| {
        let wall = need(args.element, "a wall")?;
        let at = |sent: Option<[String; 2]>, what: &str| {
            sent.map(|sent| point(Some(sent), what).map(steps_of))
                .transpose()
        };
        let to = [at(args.start, "a start")?, at(args.end, "an end")?];
        if to.iter().all(Option::is_none) {
            return Err("This command needs a start, an end or both.".to_owned());
        }
        Ok::<_, String>((wall, to))
    })();
    let (wall, to) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    apply_planned(
        run.txn,
        run.project,
        run.edit,
        run.now_ms,
        run.claim_ms,
        move |model, _| ends::moved_ends(model, &wall, to).map_err(why),
    )
    .await
}

/// Drags a wall square to its line (this module's header).
pub(super) async fn drag_wall<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let sent = (|| {
        let wall = need(args.element, "a wall")?;
        let by = point(args.by, "a pull").map(steps_of)?;
        Ok::<_, String>((wall, by))
    })();
    let (wall, by) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    apply_planned(
        run.txn,
        run.project,
        run.edit,
        run.now_ms,
        run.claim_ms,
        move |model, _| drag::dragged(model, &wall, by).map_err(why),
    )
    .await
}

/// Flips a wall about its location line (this module's header).
pub(super) async fn flip<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let wall = match need(args.element, "a wall") {
        Ok(wall) => wall,
        Err(refusal) => return Ok(Err(refusal)),
    };
    apply_planned(
        run.txn,
        run.project,
        run.edit,
        run.now_ms,
        run.claim_ms,
        move |model, sense| flip::flipped(model, &wall, sense).map_err(why),
    )
    .await
}
