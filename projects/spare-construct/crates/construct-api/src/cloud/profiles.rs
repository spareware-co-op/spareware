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
//! | `profile.delete` | `profile`, `instead` (optional) | Its record goes; with `instead`, every member made from it is made from that profile in the same entry |
//!
//! `shape` is a profile as a person sends it: its word under `shape`, then each of its sizes by
//! the name construct-profiles gives it (`fields`), a length as typed text and a ring of corners as
//! `[u, v]` pairs of it: `{"shape":"rectangle","width":"50 mm","depth":"150 mm"}`,
//! `{"shape":"own","outline":[["0","0"],["20 mm","0"],["10 mm","40 mm"]]}`. The shapes and their
//! sizes are construct-profiles' (its FORMAT.md's table); nothing here names one, so a new kind of
//! profile needs nothing here. Each is checked by construct-profiles and refused in its words.
//!
//! What the members made from a profile need is theirs to say: the curtain wall tool guards
//! `profile.change` (every curtain wall type made from it must still take it: a corner profile
//! only on its vertical borders) and `profile.delete` (refused while a type is made from it,
//! naming the types), as a tool guards the generic commands ([`crate::cloud::curtains`]). What a
//! tool makes from a profile it says itself ([`Tool::made_from_profile`]): the page lists it
//! beside the profile, and `profile.delete` with `instead` writes each such record made from the
//! other profile as the profile goes, so the tools that make nothing from profiles are not named
//! here and a new one needs nothing here. The generic commands are not a back door
//! ([`generic_rules`]): a profile's record is not made, changed, moved nor deleted by `element.*`
//! or `hosted.place`.
//!
//! A record that does not read (written by other code, or damaged) is still renamed, changed to a
//! new shape and taken out: only what it is called and that it is a profile's record are asked.
//!
//! For the page, without the log (job 14.1d, the page's profile editor): [`read_profiles`], the
//! kinds of profile there are with their sizes, and a document's profiles, each with its shape as
//! these commands take it and its outline to draw; and [`read_length`], a length typed for a
//! profile read as these commands read a size, for a draft the page sends with one later (an
//! outline's corners). It names no kind either: the kinds and their
//! sizes are construct-profiles' own list, so a new kind is listed, made and changed on the page
//! with nothing written here or there.
//!
//! Typed text is read with construct-params' metric display settings until a project keeps its
//! own. Nothing here reads a clock or a random number.

use crate::cloud::Tools;
use crate::cloud::elements::ElementTool;
use crate::cloud::floors::{Answer, Run, length, need, why};
use crate::cloud::hosting::HostingTool;
use crate::cloud::tool::Tool;
use construct_model::element::Element;
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_profiles::{
    Field, Holds, KIND, LEAST_SIZE, MOST_CORNERS, MOST_SIZE, Profile, ProfileError, Shape, Size,
    fields, is_record, name_of, read_record, record, words,
};
use construct_regen::parameters as records;
use kit_core::Id;
use kit_ops::{Change, Edit};
use kit_store::{Place, Reader, StoreError, Txn};
use kit_sync::{Applied, Outcome, claims};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};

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
    shape: Option<Map<String, Json>>,
    /// `profile.delete`: the profile every member made from the one taken out is made from instead.
    #[serde(default, with = "kit_ops::id::option")]
    instead: Option<Id>,
}

/// A profile from a shape as a person sends it: its word under `shape`, then each of its kind's
/// sizes by the name construct-profiles gives it ([`fields`]), a length as typed text and a ring of
/// corners as `[u, v]` pairs of it; checked by construct-profiles. Nothing here names a kind.
fn profile_from(sent: &Map<String, Json>) -> Result<Profile, String> {
    let word = sent
        .get("shape")
        .and_then(Json::as_str)
        .ok_or_else(|| "A shape needs its word, under \"shape\".".to_owned())?;
    let fields = fields(word).ok_or_else(|| why(ProfileError::UnknownShape(word.to_owned())))?;
    if let Some(other) = sent
        .keys()
        .find(|key| *key != "shape" && !fields.iter().any(|field| field.name == *key))
    {
        return Err(format!("A {word} has no size {other}."));
    }
    let sizes = fields
        .iter()
        .map(|field| {
            let value = sent
                .get(field.name)
                .ok_or_else(|| format!("A {word} needs its {}.", field.name))?;
            Ok((field.name, typed(value, field)?))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Profile::new(Shape::new(word, sizes).map_err(why)?).map_err(why)
}

/// One size of a shape as a person sends it, for `field`.
fn typed(value: &Json, field: &Field) -> Result<Size, String> {
    let text = |value: &Json| {
        value
            .as_str()
            .ok_or_else(|| format!("The {} is typed text.", field.name))
            .and_then(length)
    };
    match field.holds {
        Holds::Length => text(value).map(Size::Length),
        Holds::Corners => value
            .as_array()
            .ok_or_else(|| format!("The {} is a list of corners.", field.name))?
            .iter()
            .map(|corner| match corner.as_array().map(Vec::as_slice) {
                Some([u, v]) => Ok([text(u)?, text(v)?]),
                _ => Err(format!(
                    "Each corner of the {} is a pair of lengths.",
                    field.name
                )),
            })
            .collect::<Result<Vec<_>, String>>()
            .map(Size::Corners),
    }
}

/// The profile a `profile.change` sends, with the profile it is for; none for another command or
/// one whose arguments do not read (the command itself then refuses it). For the tools that guard
/// this one.
pub(crate) fn changed_to(edit: &Edit) -> Option<(Id, Profile)> {
    if edit.cmd != CHANGE {
        return None;
    }
    let args: Args = serde_json::from_value(edit.args.clone()).ok()?;
    Some((args.profile?, profile_from(&args.shape?).ok()?))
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

/// The profile a `profile.delete` asks every member made from the one it takes out to be made from
/// instead; none for another command, or a delete that asks none. For the tools that guard this one.
pub(crate) fn deleted_instead(edit: &Edit) -> Option<Id> {
    if edit.cmd != DELETE {
        return None;
    }
    let args: Args = serde_json::from_value(edit.args.clone()).ok()?;
    args.instead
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

/// The profile record `id` of the document as it is now, and the record's hash, whether or not
/// its shape reads. The inner error is why not: no profile of that id.
async fn record_in<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    id: &Id,
) -> Result<Result<(Id, Element), String>, StoreError> {
    match records::read_element(reader, project, document, id).await? {
        Some((hash, element)) if is_record(&element) => Ok(Ok((hash, element))),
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
        let profile = profile_from(&need(args.shape, "a shape")?)?;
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
    let (_, old) = match record_in(run.txn, run.project, run.document, &id).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    // A rename keeps the record as it is but for its name, so one whose shape does not read is
    // renamed all the same; a change writes the record anew from the shape sent.
    let made = if rename {
        need(args.name, "a name").and_then(|name| {
            if name.trim().is_empty() {
                Err("A profile's name can't be empty.".to_owned())
            } else {
                Ok(Element {
                    name,
                    ..old.clone()
                })
            }
        })
    } else {
        need(args.shape, "a shape")
            .and_then(|sent| profile_from(&sent))
            .and_then(|profile| record(run.document, &id, &old.name, &profile).map_err(why))
    };
    match made {
        Ok(made) if made == old => Ok(Err(format!("{} is already so.", old.name))),
        Ok(made) => run.put_claimed(&made).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

async fn delete<T: Txn>(run: &mut Run<'_, T>, args: Args) -> Answer {
    let id = match need(args.profile, "a profile") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let (hash, _) = match record_in(run.txn, run.project, run.document, &id).await? {
        Ok(found) => found,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if let Some(instead) = &args.instead {
        if *instead == id {
            return Ok(Err(
                "A profile can't be taken out with itself in its place.".to_owned(),
            ));
        }
        match record_in(run.txn, run.project, run.document, instead).await? {
            Ok((_, other)) => {
                if let Err(e) = read_record(&other) {
                    return Ok(Err(why(e)));
                }
            }
            Err(refusal) => return Ok(Err(refusal)),
        }
    }
    if let Err(refusal) = run.claim(&id).await? {
        return Ok(Err(refusal));
    }
    // Every record made from it, made from the other profile instead, each claimed as it is
    // written: one another person is working on turns the whole delete back.
    let (mut changes, mut taken) = (Vec::new(), Vec::new());
    if let Some(instead) = &args.instead {
        let made =
            match Tools::made_from_profile(run.txn, run.project, run.document, &id, Some(instead))
                .await?
            {
                Ok(made) => made,
                Err(refusal) => return Ok(Err(refusal)),
            };
        for record in made.into_iter().filter_map(|made| made.instead) {
            let claim = match run.claim(&record.id).await? {
                Ok(claim) => claim,
                Err(refusal) => return Ok(Err(refusal)),
            };
            changes.push(run.put(&record).await?);
            taken.push(claims::take(run.txn, run.project, run.document, &record.id, claim).await?);
        }
    }
    let pointer = Place::Piece {
        project: run.project.clone(),
        document: run.document.clone(),
        piece: id.clone(),
    };
    run.txn.delete(pointer.key()).await?;
    claims::release(run.txn, run.project, run.document, &id).await?;
    changes.push(Change {
        piece: id,
        before: Some(hash),
        after: None,
    });
    Ok(Ok(Applied {
        changes,
        claims: taken,
        ..Applied::default()
    }))
}

/// The kinds of profile and a document's profiles, as the page lists them for its profile editor.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ProfilesView {
    /// Every kind of profile, in construct-profiles' order, each with its sizes.
    pub kinds: Vec<KindView>,
    /// Every profile of the document, by name, then ID.
    pub profiles: Vec<ProfileView>,
    /// The least a size may be, and the least a part may measure across, as typed text.
    pub least: String,
    /// The most a size may be, and the most a profile's box may measure each way, as typed text.
    pub most: String,
    /// The most corners a person's own outline may have.
    pub most_corners: usize,
}

/// One kind of profile: what `profile.create` and `profile.change` take for it.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct KindView {
    /// Its word, sent under `shape`.
    pub shape: &'static str,
    /// Its name, as a person reads it: the kind's own (construct-profiles' `name_of`).
    pub name: &'static str,
    /// Its sizes, in the order it gives them.
    pub sizes: Vec<SizeView>,
}

/// One size of a kind of profile.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct SizeView {
    /// Its name: the key it is sent under.
    pub name: &'static str,
    /// What it holds: `length` (typed text) or `corners` (a list of `[u, v]` pairs of typed
    /// text).
    pub holds: &'static str,
}

/// One profile of a document.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ProfileView {
    /// Its ID.
    pub id: String,
    /// Its name.
    pub name: String,
    /// What was read of it; none for a record that does not read.
    #[serde(flatten)]
    pub read: Option<ReadView>,
    /// Why its record does not read, in construct-profiles' words; none for one that does.
    pub refusal: Option<String>,
    /// What is made from it, each in words, as the tools that make it say
    /// ([`Tool::made_from_profile`]); empty when nothing is.
    pub used: Vec<String>,
}

/// What a profile's record holds, and what is worked out of it.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ReadView {
    /// Its shape as `profile.create` and `profile.change` take it: its word under `shape`, then
    /// each size as typed text that reads back exactly ([`shape_args`]).
    pub shape: Json,
    /// Whether it is drawn for a corner: it stands only where a member ends at one.
    pub corner: bool,
    /// Its box's width, along `u`, as typed text.
    pub width: String,
    /// Its box's depth, along `v`, as typed text.
    pub depth: String,
    /// Its outline in its own frame, in grid steps: the outer ring, anticlockwise, then each
    /// hole, clockwise; each ring its corners `[u, v]` in order.
    pub outline: Vec<Vec<[i64; 2]>>,
}

/// A length as typed text that reads back exactly.
fn shown(l: Length) -> String {
    l.to_string()
}

/// The shape `given` as `profile.create` and `profile.change` take it: its word under `shape`,
/// then each of its sizes by its name, a length as typed text that reads back exactly and a ring
/// of corners as `[u, v]` pairs of it. Sent back as it is, it makes the same profile. (Not named
/// `shape` here: the server's swap test bars the stand-in's field, a shape's `w`, as text in this
/// folder.)
#[must_use]
pub fn shape_args(given: &Shape) -> Json {
    let mut args = Map::new();
    args.insert("shape".to_owned(), Json::from(given.word()));
    for (name, size) in given.sizes() {
        let value = match size {
            Size::Length(l) => Json::from(shown(*l)),
            Size::Corners(ring) => ring
                .iter()
                .map(|[u, v]| Json::from(vec![shown(*u), shown(*v)]))
                .collect(),
        };
        args.insert(name.to_owned(), value);
    }
    Json::Object(args)
}

/// A length typed for a profile, read as the profile commands read a size ([`read_length`]).
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct LengthView {
    /// The length as the commands take it and the listing shows it, which reads back exactly:
    /// `100 mm`.
    pub length: String,
    /// The same, in grid steps.
    pub steps: i64,
}

/// Reads `typed` as the profile commands read a size of a profile, for the page's drafts (an
/// outline's corners), which are sent with a command later: `0.1 m` is `100 mm`.
///
/// # Errors
///
/// The reader's words when the text is not a length.
pub fn read_length(typed: &str) -> Result<LengthView, String> {
    let read = length(typed)?;
    Ok(LengthView {
        length: shown(read),
        steps: read.steps(),
    })
}

/// A ring of an outline, in grid steps.
fn steps_of(ring: &[[Length; 2]]) -> Vec<[i64; 2]> {
    ring.iter().map(|[u, v]| [u.steps(), v.steps()]).collect()
}

/// Every kind of profile construct-profiles lists, in its order, with its sizes.
fn kinds_view() -> Vec<KindView> {
    words()
        .map(|word| KindView {
            shape: word,
            name: name_of(word).unwrap_or(word),
            sizes: fields(word)
                .unwrap_or_default()
                .iter()
                .map(|field| SizeView {
                    name: field.name,
                    holds: match field.holds {
                        Holds::Length => "length",
                        Holds::Corners => "corners",
                    },
                })
                .collect(),
        })
        .collect()
}

/// One profile's record as the page lists it: read strictly, as the builders read it, so what
/// the page shows is what a member is made from; one that does not read keeps its ID and name and
/// says why. `used` is what is made from it.
fn profile_view(element: &Element, used: Vec<String>) -> ProfileView {
    let (read, refusal) = match read_record(element) {
        Ok(profile) => {
            let outline = profile.outline();
            let rings = std::iter::once(outline.outer())
                .chain(outline.holes().iter().map(Vec::as_slice))
                .map(steps_of)
                .collect();
            let read = ReadView {
                shape: shape_args(profile.shape()),
                corner: profile.is_corner(),
                width: shown(profile.width()),
                depth: shown(profile.depth()),
                outline: rings,
            };
            (Some(read), None)
        }
        Err(e) => (None, Some(why(e))),
    };
    ProfileView {
        id: element.id.to_string(),
        name: element.name.clone(),
        read,
        refusal,
        used,
    }
}

/// The kinds of profile there are and the document's profiles as they are now, each with what is
/// made from it, for the page's profile editor (job 14.1d). The inner error is a tool's: its
/// records that may be made from a profile do not read.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn read_profiles<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
) -> Result<Result<ProfilesView, String>, StoreError> {
    let records: Vec<Element> = records::read_document(reader, project, document)
        .await?
        .into_values()
        .map(|(_, record)| record)
        .filter(is_record)
        .collect();
    let mut profiles = Vec::with_capacity(records.len());
    for record in &records {
        let used =
            match Tools::made_from_profile(reader, project, document, &record.id, None).await? {
                Ok(made) => made.into_iter().map(|made| made.words).collect(),
                Err(refusal) => return Ok(Err(refusal)),
            };
        profiles.push(profile_view(record, used));
    }
    profiles.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    Ok(Ok(ProfilesView {
        kinds: kinds_view(),
        profiles,
        least: shown(LEAST_SIZE),
        most: shown(MOST_SIZE),
        most_corners: MOST_CORNERS,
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

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    reason = "test code; the rules are for the crate's own code"
)]
mod tests {
    use super::*;
    use construct_profiles::SHAPE_KEY;

    /// A profile's record that does not read is listed all the same, with its ID, its name and
    /// why, in construct-profiles' words, and with nothing read of it: the page can show it and
    /// take it out. One that reads says no refusal.
    #[test]
    fn a_length_is_read_as_the_commands_read_a_size() {
        let read = |typed: &str| read_length(typed).map(|view| (view.length, view.steps));
        assert_eq!(read("0.1 m"), Ok(("100 mm".to_owned(), 640_000)));
        assert_eq!(read("12.7"), Ok(("12.7 mm".to_owned(), 81_280)));
        assert_eq!(read("-12.5 mm"), Ok(("-12.5 mm".to_owned(), -80_000)));
        assert_eq!(read("19.05 mm"), Ok(("19.05 mm".to_owned(), 121_920)));
        assert!(read("a long way").is_err());
    }

    #[test]
    fn a_record_that_does_not_read_is_listed_with_why() {
        let (document, id) = (Id::parse("doc").unwrap(), Id::parse("p-1").unwrap());
        let shape = Shape::of_lengths(
            "rectangle",
            &[
                ("width", Length::from_mm(50)),
                ("depth", Length::from_mm(150)),
            ],
        )
        .unwrap();
        let good = record(&document, &id, "Mullion", &Profile::new(shape).unwrap()).unwrap();
        let read = profile_view(&good, Vec::new());
        assert_eq!(read.refusal, None);
        assert_eq!(read.read.unwrap().width, "50 mm");

        let mut torn = good.clone();
        torn.props.insert(SHAPE_KEY.to_owned(), "{}".to_owned());
        let listed = profile_view(&torn, Vec::new());
        assert_eq!(
            (listed.id.as_str(), listed.name.as_str()),
            ("p-1", "Mullion")
        );
        assert_eq!(listed.read, None);
        let refusal = listed.refusal.clone().unwrap();
        assert!(
            refusal.contains("the profile record p-1"),
            "it names the record: {refusal}"
        );
        // As it is sent: its ID, its name and why, and no shape, box or outline.
        assert_eq!(
            serde_json::to_value(&listed).unwrap(),
            serde_json::json!({ "id": "p-1", "name": "Mullion", "refusal": refusal, "used": [] })
        );

        // A record moved off the origin is not as a profile's record is written.
        let mut moved = good;
        moved.level = 1;
        let listed = profile_view(&moved, Vec::new());
        assert_eq!(listed.read, None);
        assert!(
            listed
                .refusal
                .unwrap()
                .contains("it is not as it is written")
        );
    }
}
