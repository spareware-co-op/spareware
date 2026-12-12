//! The commands that attach a wall's top or base to what is above or below it, and detach it
//! (plan job 28.4): the Modify | Walls tab's Attach Top/Base and Detach Top/Base. Each is one
//! entry, so one undo takes it back ([`crate::cloud::undo`]).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `wall.attach` | `element` (the wall); `attach`, `top` or `base`; `to`, a floor, a ceiling or a roof | The wall with `to` added to its stored attachments at that end |
//! | `wall.detach` | `element`; `to`, or left out for every one | The wall with `to` taken from its attachments, top and base, or with none |
//!
//! What the other program does, read in it: the wall keeps every element it is attached to at an
//! end; where their outlines overlap the lowest underside wins (the regenerator's
//! `construct_regen::attach` fills, the builder parts each piece). A floor, a ceiling or a roof is
//! attached to, a top to a pitched roof's underside as one sloped face in its plane (piece A238);
//! a level is not, and walls and toposolids are later parts of the job. Detach asks for
//! the elements to detach from ("Select the roofs, floors, ceilings, toposolid, or walls from which
//! the selected walls should be detached."), and an element attached at both ends is detached at
//! both.
//!
//! Refused: a record that is not a layered wall, a `to` that is not a floor, a ceiling or a roof of this
//! model, an attachment the wall already has, a detach from an element the wall is not attached
//! to, and an attachment that would put the wall's top at or below its base anywhere, in the
//! other program's words. Another person's claim on the wall refuses it, as every wall command.
use super::{Answer, Args, Run, builds, layered_wall, need, with_arg};
use construct_regen::joins::recipe_at;
use construct_regen::parameters::At;
use construct_walls::{ATTACHED, Attached, End};
use kit_store::Txn;

/// The command Attach Top/Base sends when the element is picked.
pub(super) const ATTACH: &str = "wall.attach";
/// The command Detach Top/Base sends when an element is picked.
pub(super) const DETACH: &str = "wall.detach";

/// The kinds a wall is attached to here: construct-slabs' floors and ceilings and
/// construct-roofs' roofs.
const TARGETS: [&str; 3] = ["floor", "ceiling", construct_roofs::ROOF_KIND];

/// Attaches a wall's top or base (this module's header).
pub(super) async fn attach<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let sent = (|| {
        let wall = need(args.element.clone(), "a wall")?;
        let to = need(args.to.clone(), "an element to attach to")?;
        let word = need(args.attach.as_deref(), "top or base")?;
        let end = End::of_word(word)
            .ok_or_else(|| format!("A wall is attached at its top or its base, not {word}."))?;
        Ok::<_, String>((wall, to, end))
    })();
    let (id, to, end) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let wall = match layered_wall(run, &id).await? {
        Ok(wall) => wall,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let target = match run.current(&to).await? {
        Some((_, record)) if TARGETS.contains(&record.kind.as_str()) => record,
        Some((_, record)) => {
            return Ok(Err(format!(
                "A wall's top or base is attached to a floor, a ceiling or a roof; {} is not one.",
                record.name
            )));
        }
        None => return Ok(Err(format!("{to} is not in this model."))),
    };
    let mut attached = match Attached::of(wall.recipe.args.get(ATTACHED)) {
        Ok(attached) => attached,
        Err(e) => return Ok(Err(format!("{}: {e}", wall.name))),
    };
    if !attached.at_mut(end).insert(to.to_string()) {
        return Ok(Err(format!(
            "{}'s {} is already attached to {}.",
            wall.name,
            end.word(),
            target.name
        )));
    }
    let record = with_arg(&wall, ATTACHED, attached.to_json());
    // What the builders would make of it, read the way they read it: the wall's top at or below
    // its base anywhere is refused in the builder's words.
    let built = match recipe_at(run.txn, run.project, run.document, &record, At::Now).await? {
        Ok(filled) => builds(&filled),
        Err(failed) => Err(failed),
    };
    if let Err(failed) = built {
        return Ok(Err(failed.message));
    }
    run.put_checked(&record).await
}

/// Detaches a wall from one element it is attached to, or from all (this module's header).
pub(super) async fn detach<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let id = match need(args.element.clone(), "a wall") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let wall = match layered_wall(run, &id).await? {
        Ok(wall) => wall,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let mut attached = match Attached::of(wall.recipe.args.get(ATTACHED)) {
        Ok(attached) => attached,
        Err(e) => return Ok(Err(format!("{}: {e}", wall.name))),
    };
    if attached.is_empty() {
        return Ok(Err(format!("{} is not attached to anything.", wall.name)));
    }
    match &args.to {
        Some(to) => {
            let mut taken = false;
            for end in End::ALL {
                taken |= attached.at_mut(end).remove(&to.to_string());
            }
            if !taken {
                return Ok(Err(format!("{} is not attached to {to}.", wall.name)));
            }
        }
        None => attached = Attached::default(),
    }
    let record = with_arg(&wall, ATTACHED, attached.to_json());
    run.put_checked(&record).await
}
