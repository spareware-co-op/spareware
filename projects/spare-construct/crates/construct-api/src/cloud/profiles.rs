//! The commands that make and change the document's profiles (job 14.1c, CON-A4-F6-P1, piece
//! A126): the cross-sections mullions (and, from job 18.1, beams) are made from. They go through
//! the same edit log as `element.*`, with the same access check (`model.edit`) and the same
//! claims: a profile another person is working on is refused. Each is one entry, so one undo takes
//! back all it wrote ([`crate::cloud::undo`]).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `profile.create` | `profile` (its id), `name` (default the id), `shape` | The profile's record (construct-profiles' `record`) |
//! | `profile.change` | `profile`, `shape` | Its record with the new shape: every member made from it is built again |
//! | `profile.rename` | `profile`, `name` | Its record with the new name |
//! | `profile.delete` | `profile` | Its record goes |
//!
//! `shape` is a profile as a person sends it, its word and its sizes as typed text:
//! `{"shape":"rectangle","width":"50 mm","depth":"150 mm"}`, `{"shape":"circle","diameter":..}`,
//! `{"shape":"angle","width":..,"depth":..,"thickness":..}`, `{"shape":"tee","width":..,"depth":..,
//! "flange":..,"web":..}`, `{"shape":"i", the same}`, `{"shape":"box","width":..,"depth":..,"wall":
//! ..}`, `{"shape":"own","outline":[[u,v],...]}`, `{"shape":"corner-angle","width":..,"depth":..,
//! "thickness":..}`, `{"shape":"corner-v","size":..,"thickness":..}`, `{"shape":"corner-trapezoid",
//! "size":..,"cut":..}` and `{"shape":"corner-round","radius":..}` (construct-profiles' `Shape`).
//! Each is checked by construct-profiles and refused in its words.
//!
//! What the members made from a profile need is theirs to say: the curtain wall tool guards
//! `profile.change` (every curtain wall type made from it must still take it: a corner profile
//! only on its vertical borders) and `profile.delete` (refused while a type is made from it,
//! naming the types), as a tool guards the generic commands ([`crate::cloud::curtains`]). The
//! generic commands are not a back door ([`generic_rules`]): a profile's record is not made,
//! changed, moved nor deleted by `element.*` or `hosted.place`.
//!
//! Typed text is read with construct-params' metric display settings until a project keeps its
//! own. Nothing here reads a clock or a random number.

use crate::cloud::elements::ElementTool;
use crate::cloud::floors::{Answer, Run, length, need, why};
use crate::cloud::hosting::HostingTool;
use crate::cloud::tool::Tool;
use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_profiles::{KIND, Profile, ProfileError, Shape, is_record, read_record, record};
use construct_regen::parameters as records;
use kit_core::Id;
use kit_ops::{Change, Edit};
use kit_store::{Place, Reader, StoreError, Txn};
use kit_sync::{Applied, Outcome, claims};
use serde::Deserialize;

/// Every command here.
pub const COMMANDS: [&str; 4] = [CREATE, CHANGE, RENAME, DELETE];
/// Makes a profile.
pub const CREATE: &str = "profile.create";
/// Changes a profile's shape.
pub const CHANGE: &str = "profile.change";
/// Renames a profile.
pub const RENAME: &str = "profile.rename";
/// Takes a profile out of the document.
pub const DELETE: &str = "profile.delete";

/// Whether a command is one of these.
#[must_use]
pub fn is_command(cmd: &str) -> bool {
    COMMANDS.contains(&cmd)
}

/// The profile tool ([`Tool`]): the document's profiles, made, changed, renamed and taken out.
pub struct ProfileTool;

impl Tool for ProfileTool {
    const NAME: &'static str = "profile";
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, HostingTool::NAME];

    async fn apply<T: Txn>(
        txn: &mut T,
        project: &Id,
        context: &kit_sync::Context<'_>,
        edit: &Edit,
        claim_ms: u64,
    ) -> Result<Outcome, StoreError> {
        apply(txn, project, context, edit, claim_ms).await
    }

    async fn guard<T: Txn>(
        txn: &mut T,
        project: &Id,
        edit: &Edit,
    ) -> Result<Result<(), String>, StoreError> {
        generic_rules(txn, project, edit).await
    }
}

/// The arguments of every command here; each uses some of them.
#[derive(Deserialize, Default)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    profile: Option<Id>,
    name: Option<String>,
    shape: Option<ShapeArgs>,
}

/// A shape as a person sends it: its word, then its sizes as typed text.
#[derive(Deserialize)]
#[serde(tag = "shape", rename_all = "kebab-case", deny_unknown_fields)]
enum ShapeArgs {
    Rectangle {
        width: String,
        depth: String,
    },
    Circle {
        diameter: String,
    },
    Angle {
        width: String,
        depth: String,
        thickness: String,
    },
    Tee {
        width: String,
        depth: String,
        flange: String,
        web: String,
    },
    I {
        width: String,
        depth: String,
        flange: String,
        web: String,
    },
    #[serde(rename = "box")]
    Hollow {
        width: String,
        depth: String,
        wall: String,
    },
    Own {
        outline: Vec<[String; 2]>,
    },
    CornerAngle {
        width: String,
        depth: String,
        thickness: String,
    },
    CornerV {
        size: String,
        thickness: String,
    },
    CornerTrapezoid {
        size: String,
        cut: String,
    },
    CornerRound {
        radius: String,
    },
}

/// A profile from what a person sent, checked by construct-profiles.
fn profile_from(sent: ShapeArgs) -> Result<Profile, String> {
    let shape = match sent {
        ShapeArgs::Rectangle { width, depth } => Shape::Rectangle {
            width: length(&width)?,
            depth: length(&depth)?,
        },
        ShapeArgs::Circle { diameter } => Shape::Circle {
            diameter: length(&diameter)?,
        },
        ShapeArgs::Angle {
            width,
            depth,
            thickness,
        } => Shape::Angle {
            width: length(&width)?,
            depth: length(&depth)?,
            thickness: length(&thickness)?,
        },
        ShapeArgs::Tee {
            width,
            depth,
            flange,
            web,
        } => Shape::Tee {
            width: length(&width)?,
            depth: length(&depth)?,
            flange: length(&flange)?,
            web: length(&web)?,
        },
        ShapeArgs::I {
            width,
            depth,
            flange,
            web,
        } => Shape::I {
            width: length(&width)?,
            depth: length(&depth)?,
            flange: length(&flange)?,
            web: length(&web)?,
        },
        ShapeArgs::Hollow { width, depth, wall } => Shape::Hollow {
            width: length(&width)?,
            depth: length(&depth)?,
            wall: length(&wall)?,
        },
        ShapeArgs::Own { outline } => Shape::Own {
            outline: outline
                .iter()
                .map(|[u, v]| Ok([length(u)?, length(v)?]))
                .collect::<Result<Vec<[Length; 2]>, String>>()?,
        },
        ShapeArgs::CornerAngle {
            width,
            depth,
            thickness,
        } => Shape::CornerAngle {
            width: length(&width)?,
            depth: length(&depth)?,
            thickness: length(&thickness)?,
        },
        ShapeArgs::CornerV { size, thickness } => Shape::CornerV {
            size: length(&size)?,
            thickness: length(&thickness)?,
        },
        ShapeArgs::CornerTrapezoid { size, cut } => Shape::CornerTrapezoid {
            size: length(&size)?,
            cut: length(&cut)?,
        },
        ShapeArgs::CornerRound { radius } => Shape::CornerRound {
            radius: length(&radius)?,
        },
    };
    Profile::new(shape).map_err(why)
}

/// The profile a `profile.change` sends, with the profile it is for; none for another command or
/// one whose arguments do not read (the command itself then refuses it). For the tools that guard
/// this one.
pub(crate) fn changed_to(edit: &Edit) -> Option<(Id, Profile)> {
    if edit.cmd != CHANGE {
        return None;
    }
    let args: Args = serde_json::from_value(edit.args.clone()).ok()?;
    Some((args.profile?, profile_from(args.shape?).ok()?))
}

/// The profile a `profile.change` or a `profile.delete` is for; none for another command. For the
/// tools that guard this one.
pub(crate) fn changed_or_deleted(edit: &Edit) -> Option<Id> {
    if edit.cmd != CHANGE && edit.cmd != DELETE {
        return None;
    }
    let args: Args = serde_json::from_value(edit.args.clone()).ok()?;
    args.profile
}

/// The profile `id` of the document as it is now, as construct-profiles reads its record:
/// [`ProfileError::Missing`] when the document holds no profile of that id. For the tools whose
/// members are made from profiles.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub(crate) async fn section_of<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    id: &Id,
) -> Result<Result<Profile, ProfileError>, StoreError> {
    Ok(
        match records::read_element(reader, project, document, id).await? {
            Some((_, element)) if is_record(&element) => read_record(&element),
            _ => Err(ProfileError::Missing(id.clone())),
        },
    )
}

/// The profile `id` of the document as it is now, with its record and the record's hash. The
/// inner error is why not: no such profile, or a record that does not read.
async fn profile_in<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    id: &Id,
) -> Result<Result<(Id, Element, Profile), String>, StoreError> {
    match records::read_element(reader, project, document, id).await? {
        Some((hash, element)) if is_record(&element) => Ok(read_record(&element)
            .map(|profile| (hash, element, profile))
            .map_err(why)),
        _ => Ok(Err(format!("There is no profile {id} in this document."))),
    }
}

/// Runs one of the commands here.
///
/// # Errors
///
/// A [`StoreError`] when the store fails. A command refused is the outcome's error, in words.
pub async fn apply<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &kit_sync::Context<'_>,
    edit: &Edit,
    claim_ms: u64,
) -> Answer {
    let args: Args = match serde_json::from_value(edit.args.clone()) {
        Ok(args) => args,
        Err(e) => return Ok(Err(format!("That edit isn't valid: {e}"))),
    };
    let mut run = Run {
        txn,
        project,
        document: &edit.target,
        edit,
        now_ms: context.now_ms,
        claim_ms,
    };
    match edit.cmd.as_str() {
        CREATE => create(&mut run, args).await,
        CHANGE | RENAME => change(&mut run, args, edit.cmd == RENAME).await,
        DELETE => delete(&mut run, args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

async fn create<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let sent = (|| {
        let id = need(args.profile, "a profile")?;
        let profile = profile_from(need(args.shape, "a shape")?)?;
        let name = args.name.unwrap_or_else(|| id.to_string());
        if name.trim().is_empty() {
            return Err("A profile's name can't be empty.".to_owned());
        }
        Ok::<_, String>((id, name, profile))
    })();
    let (id, name, profile) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Some((_, other)) = run.current(&id).await? {
        return Ok(Err(format!(
            "{id} is already the id of {} in this document.",
            other.name
        )));
    }
    match record(run.document, &id, &name, &profile) {
        Ok(made) => run.put_claimed(&made).await,
        Err(e) => Ok(Err(why(e))),
    }
}

/// `profile.change` (a new shape) or, with `rename`, `profile.rename` (a new name).
async fn change<T: Txn>(run: &mut Run<'_, T>, args: Args, rename: bool) -> Answer {
    let id = match need(args.profile, "a profile") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (_, old, profile) = match profile_in(run.txn, run.project, run.document, &id).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let sent = if rename {
        need(args.name, "a name").and_then(|name| {
            if name.trim().is_empty() {
                Err("A profile's name can't be empty.".to_owned())
            } else {
                Ok((name, profile))
            }
        })
    } else {
        need(args.shape, "a shape")
            .and_then(profile_from)
            .map(|profile| (old.name.clone(), profile))
    };
    let (name, profile) = match sent {
        Ok(sent) => sent,
        Err(refusal) => return Ok(Err(refusal)),
    };
    match record(run.document, &id, &name, &profile) {
        Ok(made) if made == old => Ok(Err(format!("{} is already so.", old.name))),
        Ok(made) => run.put_claimed(&made).await,
        Err(e) => Ok(Err(why(e))),
    }
}

async fn delete<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let id = match need(args.profile, "a profile") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (hash, _, _) = match profile_in(run.txn, run.project, run.document, &id).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Err(refusal) = run.claim(&id).await? {
        return Ok(Err(refusal));
    }
    let pointer = Place::Piece {
        project: run.project.clone(),
        document: run.document.clone(),
        piece: id.clone(),
    };
    run.txn.delete(pointer.key()).await?;
    claims::release(run.txn, run.project, run.document, &id).await?;
    Ok(Ok(Applied {
        changes: vec![Change {
            piece: id,
            before: Some(hash),
            after: None,
        }],
        ..Applied::default()
    }))
}

/// The rules of the generic commands for a profile's record: it is made by `profile.create`,
/// changed by `profile.change` and `profile.rename` and taken out by `profile.delete`, never by
/// `element.create`, `hosted.place`, `element.set`, `element.move` nor `element.delete`. The inner
/// error is the refusal, naming the command to use.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn generic_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    #[derive(Deserialize, Default)]
    struct Generic {
        #[serde(default, with = "kit_ops::id::option")]
        element: Option<Id>,
        kind: Option<String>,
        recipe: Option<Recipe>,
    }
    let Ok(args) = serde_json::from_value::<Generic>(edit.args.clone()) else {
        return Ok(Ok(()));
    };
    let a_record = args.kind.as_deref() == Some(KIND)
        || args.recipe.as_ref().is_some_and(|recipe| recipe.op == KIND);
    if matches!(
        edit.cmd.as_str(),
        "element.create" | "hosted.place" | "element.set"
    ) && a_record
    {
        return Ok(Err(
            "A profile is made with profile.create, which checks its shape.".to_owned(),
        ));
    }
    if !matches!(
        edit.cmd.as_str(),
        "element.set" | "element.move" | "element.delete"
    ) {
        return Ok(Ok(()));
    }
    let Some(id) = &args.element else {
        return Ok(Ok(()));
    };
    match records::read_element(txn, project, &edit.target, id).await? {
        Some((_, record)) if is_record(&record) => Ok(Err(format!(
            "{} is a profile of this document: change it with profile.change or profile.rename, \
             or take it out with profile.delete.",
            record.name
        ))),
        _ => Ok(Ok(())),
    }
}
