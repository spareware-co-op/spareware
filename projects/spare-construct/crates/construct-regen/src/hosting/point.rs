//! Hosts a placed family is put at a point on (piece A146, job 14.17; [`super::Hosting::AtPoint`]).
//! Each kind of host registers itself here, in `HOSTS`, by implementing [`PointHost`] in a file
//! of its own beside this one: a floor and a ceiling are one kind ([`super::slab`]), and a flat
//! roof or a wall's face is one more file and one more line in `HOSTS`, with nothing else here
//! or in a caller changed.
//!
//! What a kind says of itself ([`PointHost`]): whether a recipe is one, and the kinds of record
//! its hosts are listed under; which of its faces a family sits on, by what its family is hosted
//! on (a floor waste on a floor's top, a downlight on a ceiling's underside); how high that face is
//! in its frame, or why a host of its kind does not take a family yet; the layers its family's
//! voids cut, which its quantities are worked out from; and what checks a move: whether everything
//! on a host of its kind fits it, by its builder's rules asked without the engine, which every
//! command that moves, turns or mirrors a family, its host or anything else its host holds asks
//! before it keeps what it wrote (construct-api's `hosting::fit`). Its builder cuts what a family's
//! voids reach. A family stands where its host does: its level and its height are its host's
//! (construct-regen's `levels::placed`).
//!
//! What is the same for every kind is here (`seat_at`): a family sits with its origin at its
//! point, any grid point of its host's frame in plan, on its face, turned about its z axis by any
//! angle its record holds ([`crate::families::Heading`]). A quarter turn at a point on whole
//! millimetres is handed to its builder as it always was, a turn
//! ([`crate::families::TURN_ARG`]) and a placement. Anything else is handed a seat
//! ([`crate::seating::SEAT_ARG`]): its way the turn's ([`construct_families::trig::way_of`]), its
//! base and its lift the part of its point past the whole millimetres its placement holds, so
//! every corner of its solids and of its voids is the nearest grid point to where the exact turn
//! puts it, rounded once (construct-families' `Seat`).

use crate::families::{self, Heading};
use crate::seating;
use crate::wall_plan;
use construct_families::{Hosting as Wants, Seat, trig};
use construct_model::element::{Element, Placement};
use construct_model::geometry::{Edition, GeometryError, Hosted, Recipe};
use construct_params::Length;

/// A kind of host a placed family is put at a point on (this module's header).
pub trait PointHost: Sync {
    /// Whether an element of `recipe` is a host of this kind.
    fn holds(&self, recipe: &Recipe) -> bool;

    /// What a refusal calls a host of this kind (`a floor or a ceiling`).
    fn noun(&self) -> &'static str;

    /// The kinds of record a host of this kind is listed under (`floor`, `ceiling`), so that one is
    /// read as regeneration has reached it.
    fn kinds(&self) -> &'static [&'static str];

    /// The face of the host `name`, of `recipe`, that a family hosted on `wants` sits on.
    ///
    /// # Errors
    ///
    /// Why a family hosted on `wants` sits on no face of it, in words.
    fn face(&self, name: &str, recipe: &Recipe, wants: Wants) -> Result<Face, String>;

    /// How high the face of role `role` of the host `name`, of `recipe`, is in its own frame, in
    /// grid steps.
    ///
    /// # Errors
    ///
    /// A host of this kind that does not take a family yet, in its own code and words; `TooBig`.
    fn height(&self, name: &str, recipe: &Recipe, role: &str) -> Result<i64, GeometryError>;

    /// The layers of a host of `recipe` that a family's voids cut, top first ([`Band`]).
    ///
    /// # Errors
    ///
    /// Its recipe's refusals.
    fn layers(&self, recipe: &Recipe) -> Result<Vec<Band>, GeometryError>;

    /// Whether everything `hosted` on a host of `recipe` (each seated by `seat_at` or as it is
    /// hosted) fits it, by its builder's rules asked without the engine: what checks a move, a turn
    /// or a mirror of the host, of a family on it or of anything else it holds.
    ///
    /// # Errors
    ///
    /// The builder's refusal, in its words.
    fn fits(
        &self,
        edition: &Edition,
        recipe: &Recipe,
        hosted: &[Hosted<'_>],
    ) -> Result<(), GeometryError>;
}

/// The face a family sits on: its role, and the rule that puts it there in words, for a refusal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    /// The face's role (`top`).
    pub role: &'static str,
    /// The rule (`a family hosted on a floor sits on its host's top`).
    pub rule: &'static str,
}

/// One layer of a host that a family's voids cut: its function, its material, and the heights of
/// its bottom and top faces in its host's frame, in grid steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    /// The layer's function.
    pub function: String,
    /// The layer's material.
    pub material: String,
    /// The height of its bottom face.
    pub bottom: i64,
    /// The height of its top face.
    pub top: i64,
}

/// Every kind of host a family is put at a point on, in the order they are asked: one line each.
static HOSTS: [&dyn PointHost; 1] = [&super::slab::Slab];

/// The kind of host an element of `recipe` is, if a family is put at a point on it.
#[must_use]
pub fn point_host(recipe: &Recipe) -> Option<&'static dyn PointHost> {
    HOSTS.iter().copied().find(|kind| kind.holds(recipe))
}

/// The kinds of record every kind of host here is listed under, in the order they are asked.
pub fn kinds() -> impl Iterator<Item = &'static str> {
    HOSTS.iter().flat_map(|kind| kind.kinds().iter().copied())
}

/// Every kind of host a family is put at a point on, for a refusal: `a floor or a ceiling`.
#[must_use]
pub fn every_kind() -> String {
    HOSTS
        .iter()
        .map(|kind| kind.noun())
        .collect::<Vec<_>>()
        .join(", or ")
}

/// Where a placed family at the point `at` (its host's frame, in plan) on the face named `face` of
/// `host` sits in its host's frame, and its recipe as its builder is handed it (this module's
/// header). `refuse` names the family in a refusal.
///
/// # Errors
///
/// `NotAHost` for a host of no kind here, for anything but a placed family, and for a family
/// hosted on what its host is not; `NotASide` for a face that is not the one its family sits on;
/// the kind's own refusals of a host that does not take a family yet; `BadTurn` for a turn that
/// does not read; `TooBig` beyond a 64-bit number of steps.
pub(super) fn seat_at(
    edition: &Edition,
    (host, host_recipe): (&Element, &Recipe),
    (hosted, hosted_recipe): (&Element, &Recipe),
    (face, at): (&str, [Length; 2]),
    refuse: &impl Fn(&str, String) -> GeometryError,
) -> Result<(Placement, Recipe), GeometryError> {
    let Some(kind) = point_host(host_recipe) else {
        let kinds = every_kind();
        return Err(refuse(
            "NotAHost",
            format!(
                "{} is a {}, not {kinds}: a family is put at a point only on {kinds}",
                host.name, host_recipe.op
            ),
        ));
    };
    if !families::is_instance(hosted_recipe) {
        return Err(refuse(
            "NotAHost",
            format!("only a placed family is put at a point on {}", host.name),
        ));
    }
    let wants = families::hosting_of(&*families::baked(), hosted_recipe)
        .map_err(|e| refuse(&e.code, e.message))?;
    let sits = kind
        .face(&host.name, host_recipe, wants)
        .map_err(|why| refuse("NotAHost", why))?;
    let names = crate::face_names(edition, host_recipe).map_err(|e| refuse(&e.code, e.message))?;
    if !names.iter().any(|n| n.name == face && n.role == sits.role) {
        return Err(refuse(
            "NotASide",
            format!(
                "the face {face} is not {}'s {} face: {}",
                host.name, sits.role, sits.rule
            ),
        ));
    }
    let z = kind
        .height(&host.name, host_recipe, sits.role)
        .map_err(|e| refuse(&e.code, e.message))?;
    let heading = Heading::read(hosted).map_err(|why| refuse("BadTurn", why))?;
    put(hosted_recipe, [at[0].steps(), at[1].steps(), z], heading)
        .ok_or_else(|| refuse("TooBig", "it is too far from its host's origin".to_owned()))
}

/// Where a family whose origin is at the grid point `point` of its host's frame, turned by
/// `heading`, sits, and its recipe as its builder is handed it: its placement the nearest whole
/// millimetres to its point; a turn for a quarter turn at a point on whole millimetres, else a seat
/// holding the turn's way and the rest of its point (this module's header). `None` beyond a 64-bit
/// number of steps.
fn put(recipe: &Recipe, point: [i64; 3], heading: Heading) -> Option<(Placement, Recipe)> {
    let mut mm = [0_i64; 3];
    let mut rest = [0_i64; 3];
    for ((whole, left), &p) in mm.iter_mut().zip(rest.iter_mut()).zip(&point) {
        *whole = wall_plan::nearest_mm(p).0;
        *left = p.checked_sub(whole.checked_mul(Length::STEPS_PER_MM)?)?;
    }
    let [x, y, z] = mm;
    let placement = Placement { x, y, z };
    if rest == [0, 0, 0]
        && let Ok(turn) = heading.quarter_turn()
    {
        return Some((placement, families::turned(recipe, turn)));
    }
    let [rx, ry, rz] = rest;
    let way = trig::way_of(heading.angle().units());
    let seat = Seat::new(way, [rx, ry], [0, 0])?.lifted(rz);
    Some((placement, seating::with_seat(recipe, &seat)))
}
