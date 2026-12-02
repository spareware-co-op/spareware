//! A stacked wall (`wall.stacked`, job 14.5, the stacked part of CON-A4-F2-P3, piece A127): wall
//! types one above another on one line, each part a layered wall standing in its own band of the
//! wall's height, read from its filled recipe. Both builders ([`crate::kernel`] and
//! [`stand_in`]), hosting, joins, rooms and quantities read a stacked wall through this module,
//! each part as the layered wall it is ([`Stacked::parts`], [`StackedPart::recipe`]), so every
//! rule a layered wall has is a part's too and none is written twice. Note
//! CON-A4-F2-P3-stacked-walls says why it is made so.
//!
//! **What is stored.** The recipe holds a layered wall's `start`, `end`, `height` (`{"tie":"top"}`
//! or a stored length), `joining` and `wrapping`, and `parts`, written `{"wall":"stack"}` ([`stack_arg`]):
//! read from its stacked wall type before it is built, never stored ([`fill`]).
//!
//! **What is filled.** `parts`, from the base up, each `{"type", "height", "layers"}` and a
//! `wrap` when it wraps anything: its wall type's ID, its height (a stored length, or `rest` for
//! the part that takes what the others leave) and its layers as a layered wall's filled recipe
//! lists them (construct-regen's `walls`), laid out on the stack's alignment line and moved
//! across by its offset (construct-walls' `Stack::part_offsets`). The join filler adds each
//! part's `joins` (construct-regen's `joins`).
//!
//! **What is derived.** Where each part stands ([`Stacked::of`]): its band of the wall's height by
//! construct-walls' one rule (`Stack::bands`), the fixed parts their heights and the rest part what
//! they leave, exactly; a wall no taller than its fixed parts is the build failure `StackTooLow`.
//! Each part is the layered wall ([`StackedPart::wall`]) on the stacked wall's line with its own
//! layers, joints and wrapping and its band's height, standing on its band's base: what builds it
//! lifts it there.
//!
//! Depends on construct-model (recipes), construct-params (stored lengths), construct-walls (the
//! bands) and this crate's [`wall_plan`] (a layered wall's reading). Nothing here is interim.

#[cfg(feature = "server")]
pub mod fill;
pub mod stand_in;

use crate::wall_plan::{self, Layered, Plan, Strip};
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Length, Value};
use construct_walls::{LocationLine, PartHeight, Stack, StackPart};
use kit_core::Id;
use serde_json::{Value as Json, json};

/// The operation of a stacked wall.
pub const OP: &str = "wall.stacked";

/// The argument a stacked wall's parts are filled into.
pub const PARTS: &str = "parts";

/// The owner of Spare Construct's own operations.
const OWN: &str = "construct";

/// The key of the argument form that reads a stacked wall's parts from its type.
const WALL_ARG: &str = "wall";
/// What it reads: the stack.
const STACK: &str = "stack";
/// The word a part's height is filled as when it takes the rest.
const REST: &str = "rest";

/// The arguments a part's layered recipe takes from the stacked wall's own.
const SHARED: [&str; 3] = ["start", "end", construct_walls::JOINING];

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// Whether `recipe` is a stacked wall's.
#[must_use]
pub fn is_stacked(recipe: &Recipe) -> bool {
    recipe.owner == OWN && recipe.op == OP
}

/// The argument a stacked wall reads its parts from its type with: `{"wall":"stack"}`.
#[must_use]
pub fn stack_arg() -> Json {
    json!({ WALL_ARG: STACK })
}

/// Whether an argument is `{"wall":"stack"}`.
fn is_stack_arg(arg: &Json) -> bool {
    arg.as_object().is_some_and(|object| {
        object.len() == 1 && object.get(WALL_ARG).and_then(Json::as_str) == Some(STACK)
    })
}

/// Whether a recipe reads its parts from its stacked wall type.
#[must_use]
pub fn reads_stack(recipe: &Recipe) -> bool {
    recipe.args.values().any(is_stack_arg)
}

/// One part of a stacked wall, as its filled recipe gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackedPart {
    /// Its wall type's permanent ID.
    pub wall_type: String,
    /// How far its base stands above the wall's, in steps.
    pub base: i64,
    /// The part as the layered wall it is: the stacked wall's line, its own layers, joints and
    /// wrapping, and its band's height, from its own base.
    pub wall: Layered,
    /// The `wall.layered` recipe that wall reads from: what every rule of a layered wall is
    /// handed for this part.
    pub recipe: Recipe,
}

impl StackedPart {
    /// How far its top stands above the wall's base, in steps.
    #[must_use]
    pub fn top(&self) -> i64 {
        self.base.saturating_add(self.wall.height)
    }
}

/// A stacked wall, as its filled recipe gives it: its line, its height and its parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stacked {
    /// Its reference line.
    pub plan: Plan,
    /// How tall it is, from its base, in steps; above zero.
    pub height: i64,
    /// Its parts, from the base up, each standing on the one below.
    pub parts: Vec<StackedPart>,
}

/// A part's filled height: a stored length, or `rest`.
fn part_height(value: Option<&Json>, at: usize) -> Result<PartHeight, GeometryError> {
    match value.and_then(Json::as_str) {
        Some(REST) => Ok(PartHeight::Rest),
        _ => Ok(PartHeight::Fixed(Length::from_steps(
            wall_plan::stored_length(value, &format!("part {at}'s height"))?,
        ))),
    }
}

/// A stored length's text.
fn stored(steps: i64) -> Json {
    Json::String(Value::Length(Length::from_steps(steps)).stored())
}

impl Stacked {
    /// The stacked wall a filled `wall.stacked` recipe makes.
    ///
    /// # Errors
    ///
    /// `MissingArgument` for an argument that is not as the module header says; `Unfilled` for
    /// parts not yet read from the wall's type; `BadStack` for parts construct-walls refuses as a
    /// stack, in its words; `StackTooLow` for a wall no taller than its fixed parts; a part's
    /// layered wall's own refusals ([`Layered::of`]), with the part named in front; and a layered
    /// wall's line and height refusals (`ZeroLength`, `TopBelowBase`, `TooBig`).
    pub fn of(recipe: &Recipe) -> Result<Stacked, GeometryError> {
        let args = &recipe.args;
        let plan = Plan::new(
            wall_plan::point(args.get("start"), "start")?,
            wall_plan::point(args.get("end"), "end")?,
        )?;
        let height = wall_plan::height(args.get("height"))?;
        let listed = match args.get(PARTS) {
            Some(Json::Array(listed)) => listed,
            Some(Json::Object(_)) => {
                return Err(fault(
                    "Unfilled",
                    "its parts are read from its stacked wall type, which was not read before \
                     building",
                ));
            }
            _ => {
                return Err(fault(
                    "MissingArgument",
                    "parts must list the stacked wall's parts",
                ));
            }
        };
        // The bands are construct-walls' one rule; the stack is made again from the parts' types
        // and heights only, every part on the line, since its layers are laid out already.
        let mut specs = Vec::with_capacity(listed.len());
        for (at, part) in listed.iter().enumerate() {
            let named = part
                .get("type")
                .and_then(Json::as_str)
                .and_then(|text| Id::parse(text).ok())
                .ok_or_else(|| fault("MissingArgument", format!("part {at} names no type")))?;
            specs.push(StackPart {
                wall_type: named,
                height: part_height(part.get("height"), at)?,
                offset: Length::from_steps(0),
            });
        }
        let stack = Stack::new(specs, LocationLine::WallCentre)
            .map_err(|e| fault("BadStack", e.to_string()))?;
        let bands = stack
            .bands(Length::from_steps(height))
            .map_err(|e| fault("StackTooLow", e.to_string()))?;
        let mut parts = Vec::with_capacity(listed.len());
        for ((at, part), (spec, band)) in listed
            .iter()
            .enumerate()
            .zip(stack.parts().iter().zip(bands))
        {
            let mut own = serde_json::Map::new();
            for key in SHARED {
                if let Some(value) = args.get(key) {
                    own.insert(key.to_owned(), value.clone());
                }
            }
            own.insert("height".to_owned(), stored(band.height.steps()));
            for key in ["layers", wall_plan::WRAP, wall_plan::JOINS] {
                if let Some(value) = part.get(key) {
                    own.insert(key.to_owned(), value.clone());
                }
            }
            let recipe = Recipe::construct(wall_plan::OP, own.into_iter().collect());
            let wall = Layered::of(&recipe)
                .map_err(|e| fault(&e.code, format!("part {at}: {}", e.message)))?;
            parts.push(StackedPart {
                wall_type: spec.wall_type.as_str().to_owned(),
                base: band.base.steps(),
                wall,
                recipe,
            });
        }
        Ok(Stacked {
            plan,
            height,
            parts,
        })
    }

    /// The part whose band holds the height `up` above the wall's base: the first part for a
    /// height at or below its base, the last for one at or above its top. Where an element hosted
    /// at that height (a door's foot) is seated.
    #[must_use]
    pub fn part_at(&self, up: i64) -> usize {
        let last = self.parts.len().saturating_sub(1);
        self.parts
            .iter()
            .position(|part| up < part.top())
            .unwrap_or(last)
    }

    /// The layered wall an element hosted `up` above the wall's base is seated in: the part whose
    /// band holds `up` ([`Stacked::part_at`]), standing from the wall's base to its top, so the
    /// element's place is read against that part's faces and the whole wall's height, as in a
    /// layered wall. What it cuts is the builders' to share among the parts.
    ///
    /// # Errors
    /// `EmptyShape` for a wall with no part, which [`Stacked::of`] never gives.
    pub fn host(&self, up: i64) -> Result<Layered, GeometryError> {
        let mut wall = self
            .parts
            .get(self.part_at(up))
            .map(|part| part.wall.clone())
            .ok_or_else(|| fault("EmptyShape", "a stacked wall with no part"))?;
        wall.height = self.height;
        Ok(wall)
    }

    /// The offsets of the faces that bound every part across: the farthest exterior finish face
    /// and the farthest interior finish face of any part, so the strip between them holds every
    /// part in plan.
    #[must_use]
    pub fn outer(&self) -> (i64, i64) {
        let mut exterior: Option<i64> = None;
        let mut interior: Option<i64> = None;
        for part in &self.parts {
            let (e, i) = part.wall.outer();
            // Every part runs one way across: its exterior on the same side of its interior.
            let outward = e > i;
            let farther = |a: i64, b: i64, out: bool| if (a > b) == out { a } else { b };
            exterior = Some(exterior.map_or(e, |x| farther(e, x, outward)));
            interior = Some(interior.map_or(i, |x| farther(i, x, !outward)));
        }
        (exterior.unwrap_or(0), interior.unwrap_or(0))
    }

    /// The layers of every part, from the base up, each part's from the exterior: what a view
    /// lists by material.
    #[must_use]
    pub fn strips(&self) -> Vec<(usize, &Strip)> {
        self.parts
            .iter()
            .enumerate()
            .flat_map(|(at, part)| part.wall.layers.iter().map(move |strip| (at, strip)))
            .collect()
    }
}

/// A stacked wall's line as its record holds it, `start` and `end` in grid steps of its frame,
/// read without filling anything: how the walls that meet are found.
#[must_use]
pub fn line_of(recipe: &Recipe) -> Option<([i64; 2], [i64; 2])> {
    if !is_stacked(recipe) {
        return None;
    }
    let args = &recipe.args;
    Some((
        wall_plan::point(args.get("start"), "start").ok()?,
        wall_plan::point(args.get("end"), "end").ok()?,
    ))
}
