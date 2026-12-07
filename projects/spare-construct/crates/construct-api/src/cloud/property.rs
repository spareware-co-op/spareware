//! The commands that make and change a property line (job 28.31, piece A231): the boundary of a
//! lot, sketched or from a surveyor's table of distances and bearings, checked as construct-property's
//! [`PropertyLine`]. They go through the same edit log as `element.*`, with the same access check
//! (`model.edit`) and the same claims: a property line another person is working on is refused.
//! Each is one entry of one record, so one undo takes it back ([`crate::cloud::undo`]).
//!
//! | Command | Arguments | What it writes |
//! | --- | --- | --- |
//! | `property.create` | `element`, `name` (default the ID), `start` (`{"x","y"}`), one of `sides` or `rows` (with `close`, default false), and `setbacks` (default none) | A new property line |
//! | `property.set` | `element` and any of `name`, `start`, `sides` or `rows` and `close`, `setbacks` | Those changed; a new form replaces the old one whole |
//!
//! Every length is typed text (`6000`, `6 m`, `-450`), read with construct-params' metric units;
//! every bearing is typed text in the quadrant form (`N 45°30'15" E`) or an azimuth
//! ([`Bearing::parse`]). A side is `{"x","y"}` to its end, with `radius`, `turn` (`left` or
//! `right`) and `large` (default false) for an arc; a row is `{"distance","bearing"}`, with
//! `radius` and `turn` for an arc. `setbacks` is one length for each side of a closed line, or
//! `[]` for none. A refusal is the command's result, in construct-property's words after the line's
//! name, and changes nothing.
//!
//! A property line is deleted with `element.delete` (or the delete tool), as any one record is.
//! The other generic commands do not go behind these ([`generic_rules`]): `element.create` of its
//! kind or recipe, `element.set` and `element.move` of one, `level.tie` and `level.top` of one
//! (it is tied to no level), and `modify.*` of a selection holding one are refused, naming what to
//! do instead. Moving, turning and mirroring a property line with the Modify tools is a later
//! piece of job 28.31.

use crate::cloud::elements::{ElementTool, write_record};
use crate::cloud::levels::LevelTool;
use crate::cloud::modify::{self, ModifyTool};
use crate::cloud::tool::Tool;
use construct_levels::parse_length;
use construct_model::element::Element;
use construct_params::{Length, Units};
use construct_property::{
    Arc, Bearing, Form, PROPERTY_KIND, PROPERTY_OP, Point, PropertyLine, Row, Side, Turn,
    is_property, property_of, property_record,
};
use construct_regen::parameters as records;
use kit_core::Id;
use kit_ops::{Change, Claim, Edit};
use kit_store::{Place, StoreError, Txn, read_row, to_row};
use kit_sync::{Applied, Context as Ordered, Outcome, claims};
use serde::Deserialize;

/// Every command here.
pub const COMMANDS: [&str; 2] = ["property.create", "property.set"];

/// The property line tool ([`Tool`]).
pub struct PropertyTool;

impl Tool for PropertyTool {
    const NAME: &'static str = "property";
    const COMMANDS: &'static [&'static str] = &COMMANDS;
    const GUARDS: &'static [&'static str] = &[ElementTool::NAME, LevelTool::NAME, ModifyTool::NAME];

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

/// A place in plan as typed text.
#[derive(Deserialize, Clone)]
struct PlaceArgs {
    x: Option<String>,
    y: Option<String>,
}

/// A sketched side as sent.
#[derive(Deserialize, Clone)]
struct SideArgs {
    x: Option<String>,
    y: Option<String>,
    radius: Option<String>,
    turn: Option<String>,
    large: Option<bool>,
}

/// A table's row as sent.
#[derive(Deserialize, Clone)]
struct RowArgs {
    distance: Option<String>,
    bearing: Option<String>,
    radius: Option<String>,
    turn: Option<String>,
}

/// The arguments of the commands here; each uses some of them.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Args {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    name: Option<String>,
    start: Option<PlaceArgs>,
    sides: Option<Vec<SideArgs>>,
    rows: Option<Vec<RowArgs>>,
    close: Option<bool>,
    setbacks: Option<Vec<String>>,
}

/// The part of a person's row a claim needs.
#[derive(Deserialize)]
struct Named {
    name: String,
}

/// A command's answer: a store failure, or the command's own result.
type Answer = Result<Outcome, StoreError>;

fn need<T>(value: Option<T>, what: &str) -> Result<T, String> {
    value.ok_or_else(|| format!("This command needs {what}."))
}

/// Typed text as a length, with the metric units; `what` names it in a refusal.
fn length(text: Option<&str>, what: &str) -> Result<Length, String> {
    let text = need(text, what)?;
    parse_length(text, &Units::metric()).map_err(|e| format!("Its {what}: {e}."))
}

/// A place in plan from typed text.
fn place_of(x: Option<&str>, y: Option<&str>, what: &str) -> Result<Point, String> {
    Ok(Point {
        x: length(x, &format!("{what} x"))?.steps(),
        y: length(y, &format!("{what} y"))?.steps(),
    })
}

/// A turn from its word.
fn turn_of(text: Option<&str>, what: &str) -> Result<Turn, String> {
    let text = need(text, &format!("{what}'s turn"))?;
    Turn::of_word(text).ok_or_else(|| format!("{what}'s turn is left or right, not {text}."))
}

/// The form `args` give, if they give one.
fn form_of(args: &Args) -> Result<Option<Form>, String> {
    match (&args.sides, &args.rows) {
        (Some(_), Some(_)) => Err("Send sides or rows, not both.".to_owned()),
        (Some(sides), None) => {
            if args.close.is_some() {
                return Err("close goes with rows, not sides.".to_owned());
            }
            let mut out = Vec::with_capacity(sides.len());
            for (k, side) in sides.iter().enumerate() {
                let what = format!("side {}", k.saturating_add(1));
                let to = place_of(side.x.as_deref(), side.y.as_deref(), &format!("{what}'s"))?;
                let arc = match &side.radius {
                    None => {
                        if side.turn.is_some() || side.large.is_some() {
                            return Err(format!(
                                "{what} is straight: give it a radius to curve it."
                            ));
                        }
                        None
                    }
                    Some(radius) => Some(Arc {
                        radius: length(Some(radius), &format!("{what}'s radius"))?,
                        turn: turn_of(side.turn.as_deref(), &what)?,
                        large: side.large.unwrap_or(false),
                    }),
                };
                out.push(Side { to, arc });
            }
            Ok(Some(Form::Sketch(out)))
        }
        (None, Some(rows)) => {
            let mut out = Vec::with_capacity(rows.len());
            for (k, row) in rows.iter().enumerate() {
                let what = format!("row {}", k.saturating_add(1));
                let bearing =
                    Bearing::parse(need(row.bearing.as_deref(), &format!("{what}'s bearing"))?)
                        .map_err(|e| format!("{what}: {e}."))?;
                let arc = match &row.radius {
                    None => {
                        if row.turn.is_some() {
                            return Err(format!(
                                "{what} is straight: give it a radius to curve it."
                            ));
                        }
                        None
                    }
                    Some(radius) => Some((
                        length(Some(radius), &format!("{what}'s radius"))?,
                        turn_of(row.turn.as_deref(), &what)?,
                    )),
                };
                out.push(Row {
                    distance: length(row.distance.as_deref(), &format!("{what}'s distance"))?,
                    bearing,
                    arc,
                });
            }
            Ok(Some(Form::Table {
                rows: out,
                close: args.close.unwrap_or(false),
            }))
        }
        (None, None) => {
            if args.close.is_some() {
                return Err("close goes with rows: send the rows again.".to_owned());
            }
            Ok(None)
        }
    }
}

/// The setbacks `args` give, if they give them.
fn setbacks_of(args: &Args) -> Result<Option<Vec<Length>>, String> {
    let Some(sent) = &args.setbacks else {
        return Ok(None);
    };
    let mut out = Vec::with_capacity(sent.len());
    for (k, text) in sent.iter().enumerate() {
        out.push(length(
            Some(text),
            &format!("side {}'s setback", k.saturating_add(1)),
        )?);
    }
    Ok(Some(out))
}

/// What a command is run against: the store, where, who, and when the orderer says it is.
struct Run<'a, T: Txn> {
    txn: &'a mut T,
    project: &'a Id,
    document: &'a Id,
    edit: &'a Edit,
    now_ms: u64,
    claim_ms: u64,
}

impl<T: Txn> Run<'_, T> {
    /// The claim this person takes on a piece, or who else holds it.
    async fn claim(&mut self, piece: &Id) -> Result<Result<Claim, String>, StoreError> {
        let holder = claims::held_by_another(
            self.txn,
            self.project,
            self.document,
            piece,
            &self.edit.person,
            self.now_ms,
        )
        .await?;
        if let Some(claim) = holder {
            return Ok(Err(format!("{} is working on this.", claim.name)));
        }
        let person: Option<Named> =
            read_row(self.txn, &Place::Person(self.edit.person.clone()).key()).await?;
        let name = person.map_or_else(|| self.edit.person.to_string(), |person| person.name);
        Ok(Ok(Claim {
            person: self.edit.person.clone(),
            name,
            // milliseconds since 1970 plus a claim's length: far below u64::MAX
            until_ms: self.now_ms.saturating_add(self.claim_ms),
        }))
    }

    /// Writes `record` in place of the record of hash `before` (none: a new one).
    async fn write(&mut self, record: &Element, before: Option<Id>) -> Answer {
        let claim = match self.claim(&record.id).await? {
            Ok(claim) => claim,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let hash = write_record(self.txn, self.project, record).await?;
        let mut changes = Vec::new();
        if before.as_ref() != Some(&hash) {
            let pointer = Place::Piece {
                project: self.project.clone(),
                document: self.document.clone(),
                piece: record.id.clone(),
            };
            self.txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
            changes.push(Change {
                piece: record.id.clone(),
                before,
                after: Some(hash),
            });
        }
        let claim = claims::take(self.txn, self.project, self.document, &record.id, claim).await?;
        Ok(Ok(Applied {
            changes,
            claims: vec![claim],
            ..Applied::default()
        }))
    }
}

/// Runs one of these commands.
///
/// # Errors
///
/// A store error; a command that cannot be made is the outcome's error instead.
pub async fn apply<T: Txn>(
    txn: &mut T,
    project: &Id,
    context: &Ordered<'_>,
    edit: &Edit,
    claim_ms: u64,
) -> Result<Outcome, StoreError> {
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
        "property.create" => create(&mut run, &args).await,
        "property.set" => set(&mut run, &args).await,
        other => Ok(Err(format!("Unknown command {other}."))),
    }
}

/// `property.create`: a new property line.
async fn create<T: Txn>(run: &mut Run<'_, T>, args: &Args) -> Answer {
    let made = (|| {
        let id = need(args.element.clone(), "a property line")?;
        let name = args.name.clone().unwrap_or_else(|| id.to_string());
        let start = need(args.start.as_ref(), "the line's start")?;
        let start = place_of(start.x.as_deref(), start.y.as_deref(), "its start's")?;
        let form = need(form_of(args)?, "the line's sides or rows")?;
        let setbacks = setbacks_of(args)?.unwrap_or_default();
        let line = PropertyLine::new(start, form, setbacks).map_err(|e| format!("{name}: {e}."))?;
        Ok::<_, String>(property_record(&id, run.document, &name, &line))
    })();
    let record = match made {
        Ok(record) => record,
        Err(refusal) => return Ok(Err(refusal)),
    };
    if records::read_element(run.txn, run.project, run.document, &record.id)
        .await?
        .is_some()
    {
        return Ok(Err("That element already exists.".to_owned()));
    }
    run.write(&record, None).await
}

/// `property.set`: a property line's name, start, form or setbacks changed.
async fn set<T: Txn>(run: &mut Run<'_, T>, args: &Args) -> Answer {
    let id = match need(args.element.clone(), "a property line") {
        Ok(id) => id,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some((hash, record)) =
        records::read_element(run.txn, run.project, run.document, &id).await?
    else {
        return Ok(Err(format!("There is no element {id}.")));
    };
    let changed = (|| {
        let line = property_of(&record).map_err(|e| format!("{e}."))?;
        let name = args.name.clone().unwrap_or_else(|| record.name.clone());
        let start = match &args.start {
            Some(start) => place_of(start.x.as_deref(), start.y.as_deref(), "its start's")?,
            None => line.start(),
        };
        let form = form_of(args)?.unwrap_or_else(|| line.form().clone());
        let setbacks = setbacks_of(args)?.unwrap_or_else(|| line.setbacks().to_vec());
        let line = PropertyLine::new(start, form, setbacks).map_err(|e| format!("{name}: {e}."))?;
        let mut out = property_record(&record.id, &record.document, &name, &line);
        // Anything else the record carries (its phases, comments, mark) stays.
        out.props = record.props.clone();
        Ok::<_, String>(out)
    })();
    match changed {
        Ok(out) => run.write(&out, Some(hash)).await,
        Err(refusal) => Ok(Err(refusal)),
    }
}

/// The part of a generic command's arguments these rules read.
#[derive(Deserialize, Default)]
struct GenericArgs {
    #[serde(default, with = "kit_ops::id::option")]
    element: Option<Id>,
    kind: Option<String>,
    recipe: Option<construct_model::geometry::Recipe>,
    #[serde(default)]
    elements: Vec<String>,
}

/// The words for a property line made another way.
const BY_CREATE: &str =
    "A property line is made with property.create, which checks it as a property line.";

/// Whether `recipe` is a property line's.
fn a_property_recipe(recipe: &construct_model::geometry::Recipe) -> bool {
    recipe.owner == "construct" && recipe.op == PROPERTY_OP
}

/// The property line rules of the generic commands, asked before one runs: a property line is
/// made by `property.create`, not `element.create` of its kind or recipe; it is changed by
/// `property.set`, not `element.set` or `element.move`; it is tied to no level, so `level.tie`
/// and `level.top` of one are refused; and the Modify tools do not move one yet. The inner error
/// is the refusal. An edit these rules have nothing to say of is left to the command.
///
/// # Errors
///
/// A [`StoreError`] when the store fails.
pub async fn generic_rules<T: Txn>(
    txn: &mut T,
    project: &Id,
    edit: &Edit,
) -> Result<Result<(), String>, StoreError> {
    let Ok(args) = serde_json::from_value::<GenericArgs>(edit.args.clone()) else {
        return Ok(Ok(()));
    };
    let cmd = edit.cmd.as_str();
    if cmd == "element.create" {
        let kind = args.kind.as_deref() == Some(PROPERTY_KIND);
        return Ok(
            if kind || args.recipe.as_ref().is_some_and(a_property_recipe) {
                Err(BY_CREATE.to_owned())
            } else {
                Ok(())
            },
        );
    }
    let named: Vec<Id> = match cmd {
        "element.move" | "element.set" | "level.tie" | "level.top" => {
            args.element.into_iter().collect()
        }
        modify::MOVE | modify::COPY | modify::ROTATE | modify::MIRROR | modify::ARRAY => args
            .elements
            .iter()
            .filter_map(|text| Id::parse(text).ok())
            .collect(),
        _ => Vec::new(),
    };
    for id in named {
        let Some((_, record)) = records::read_element(txn, project, &edit.target, &id).await?
        else {
            if cmd == "element.set" && args.recipe.as_ref().is_some_and(a_property_recipe) {
                return Ok(Err(BY_CREATE.to_owned()));
            }
            continue;
        };
        if is_property(&record) {
            return Ok(Err(match cmd {
                "level.tie" | "level.top" => format!(
                    "{} is a property line, drawn in plan on no level.",
                    record.name
                ),
                "element.set" | "element.move" => format!(
                    "{} is a property line: its name, start, sides or rows and setbacks are \
                     changed with property.set, which checks it as a property line.",
                    record.name
                ),
                _ => format!(
                    "{} is a property line, which the Modify tools do not move yet: change its \
                     start with property.set.",
                    record.name
                ),
            }));
        }
        if cmd == "element.set" && args.recipe.as_ref().is_some_and(a_property_recipe) {
            return Ok(Err(BY_CREATE.to_owned()));
        }
    }
    Ok(Ok(()))
}
