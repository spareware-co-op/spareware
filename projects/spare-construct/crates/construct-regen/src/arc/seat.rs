//! Where a door, a window or a plain opening sits in a curved wall, and the seat its builder is
//! handed (piece A102 on piece A83's frame). An element is placed by its distance along the wall's
//! reference arc from its start (`along`, to a box's near jamb or a family's insertion point, as
//! on a straight wall) and up from its base. Its frame is the tangent to the arc at its middle
//! ([`ArcWall::tangent_wall`]): a straight wall at an angle there, with this wall's layers, in
//! which piece A83 seats it ([`crate::seating::seat_at_angle`]). So the element is square to the
//! arc at its middle, every point of it rounded once, and its seat is what a builder of a wall at
//! an angle reads; moving it along the arc moves its frame round with it.
//!
//! The server's hosting (`hosting::seat`) and the browser's package ([`seat_json`]) both seat
//! here, so a page builds what the server builds. Nothing here is interim.

use super::{ArcWall, BACK};
use crate::families;
use crate::seating::{self, SEAT_ARG};
use construct_model::element::Placement;
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::Length;

/// Where an element sits on the side `role` (`exterior` or `interior`) of the curved wall `wall`,
/// `along` its reference arc from its start and `up` from its base, and the recipe its builder is
/// handed with its seat ([`SEAT_ARG`]; a seat it already holds is never read). `key` is the
/// element's ID, for the words of a refusal.
///
/// # Errors
///
/// A [`GeometryError`] naming the element: `OpeningPastEnd` when it reaches past either end of the
/// wall along its arc, and [`seating::seat_at_angle`]'s.
pub fn seat_on_arc(
    wall: &ArcWall,
    key: &str,
    recipe: &Recipe,
    role: &str,
    along: Length,
    up: Length,
) -> Result<(Placement, Recipe), GeometryError> {
    let mut stored = recipe.clone();
    stored.args.remove(SEAT_ARG);
    let what = seating::noun(&stored);
    let refuse = |code: &str, why: String| GeometryError {
        code: code.to_owned(),
        message: format!("{what} {key}: {why}"),
    };
    let too_big = || refuse("TooBig", "it is too far from its host".to_owned());
    let length = wall.arc.length()?;
    let a = along.steps();
    let (middle, back, reach) = if families::is_instance(&stored) {
        (a, BACK, (a, a))
    } else {
        let frame = wall.tangent_wall(a, BACK)?;
        let (width, _) = seating::size_in(&frame, key, &stored, &refuse)?;
        let half = width.checked_div(2).ok_or_else(too_big)?;
        let end = a.checked_add(width).ok_or_else(too_big)?;
        (
            a.checked_add(half).ok_or_else(too_big)?,
            BACK.checked_add(half).ok_or_else(too_big)?,
            (a, end),
        )
    };
    if reach.0 < 0 || reach.1 > length {
        return Err(refuse(
            "OpeningPastEnd",
            format!(
                "it reaches past an end of its curved wall, which is {} along its arc",
                Length::from_steps(length)
            ),
        ));
    }
    let frame = wall.tangent_wall(middle, back)?;
    seating::seat_at_angle(&frame, key, &stored, role, Length::from_steps(BACK), up)
}

/// [`seat_on_arc`] for the browser's package, as [`seating::seat_json`] is for a wall at an
/// angle: the curved wall's filled recipe, the element's recipe and ID, the side's role and the
/// two offsets as stored text, all as text; `{"seat": {"placement", "recipe"}}` or
/// `{"failed": {code, message}}`.
#[must_use]
pub fn seat_json(
    wall: &Recipe,
    recipe: &Recipe,
    key: &str,
    role: &str,
    along: Length,
    up: Length,
) -> String {
    let failed = |code: &str, message: String| {
        serde_json::json!({ "failed": { "code": code, "message": message } }).to_string()
    };
    let wall = match ArcWall::of(wall) {
        Ok(wall) => wall,
        Err(e) => return failed(&e.code, e.message),
    };
    match seat_on_arc(&wall, key, recipe, role, along, up) {
        Ok((at, seated)) => {
            serde_json::json!({ "seat": { "placement": at, "recipe": seated } }).to_string()
        }
        Err(e) => failed(&e.code, e.message),
    }
}
