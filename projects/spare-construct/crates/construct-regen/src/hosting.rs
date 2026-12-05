//! Hosting (CON-A4-F3-P1): how an element hosted on another sits in its record, and where that puts
//! it. A door is hosted on a face of a wall, named by the face's persistent name, never by its
//! place in a list (chapter 20.4), at an offset along that face and up it. The regenerator builds a
//! wall together with the doors hosted on it through this module, and the server's commands check
//! a door against its wall through it, so what is refused and what is built cannot differ.
//!
//! The record (FORMAT.md, "Hosted elements"):
//!
//! - `references` holds one reference of kind [`FACE_KIND`] in this document: the host element,
//!   the face's persistent name, `want` `carrier` (an opening cut through the face does not break
//!   what is hosted on it), and the face's role as the `signature`, kept only to suggest a repair.
//! - `props` holds [`ALONG_KEY`] and [`UP_KEY`]: its offset along the face and up it, each a
//!   construct-params stored length (`length:q0:<steps>`).
//! - `placement` is where it sat when a command last wrote it. Where it sits now is read from its
//!   host ([`at`], [`in_model`]): a door moves with its wall, and its record is not rewritten.
//!
//! Where an offset puts it, in the host's frame (the frame its shape is built in): along the
//! wall's axis from its start (`end0`), whichever side it is on; up from its base; across the
//! wall, flush with the side it is hosted on, so a door as thick as its wall fills it. A wall's
//! exterior is the side on its right walking it from start to end (construct-regen's builders).
//! The opening it cuts is the builder's to decide (the kernel's `opening`): its width and height
//! through the wall's whole thickness.
//!
//! An older record, written before hosting was stored this way, is a `door.single` with a face
//! reference and no offsets ([`Hosting::ByPosition`]). It finds its host by that reference and sits
//! where its own placement puts it: its place in its host is the difference of the two placements.
//! It cuts its host as a new one does, but stays where it was placed when its host moves; a
//! `hosted.move` writes its offsets, and from then on it moves with its host. Why: the decision
//! note `projects/spare-construct/notes/CON-A4-F3-P1-hosting.md`.
//!
//! Depends on construct-model (records), construct-params (lengths and their stored text),
//! construct-families (a [`Seat`](construct_families::evaluate::Seat)) and this crate's builders'
//! face names ([`crate::face_names`]). A layered wall (`wall.layered`, job 4.1) hosts as the box
//! does: along its line from its start, the way it runs, flush with the side its element is on,
//! each to the nearest millimetre where a layer face is not on one ([`crate::wall_plan`]). A plain
//! opening through a wall (construct-openings' `opening.wall`, job 4.2) is hosted as a door is, as
//! thick as its wall. A floor opening (`opening.floor`) is hosted in its floor's plan
//! ([`Hosting::InPlan`]): a face reference to the floor's top and no offsets, its outline in the
//! floor's own frame, so it sits where its floor does. Interim: only a wall hosts on a face, only
//! on its two sides, and a box door sits flush with its side.
//!
//! A curtain wall embedded in a wall (construct-curtain's embedded recipe, job 14.1) is hosted as
//! a plain opening is, on a side of a layered wall along x or y, `along` its line from its start to
//! the curtain wall's start and `up` from its base: it stands on its host's reference line from
//! there for its own length ([`seat`] writes that line into the recipe its own builder is handed,
//! derived and never stored), and its host is handed it as the plain opening it cuts, its length
//! by its height through the wall's whole thickness ([`cut_of`]), so the opening's rules are the
//! ones it is cut by.
//!
//! A curtain system on a face of a layered wall (construct-curtain's system recipe, CON-A4-F6-P2)
//! is hosted on that side: it covers the face, its line the face's and its height its host's
//! ([`seat`] writes both into the recipe its own builder is handed), and its host is handed
//! nothing of it ([`cuts_nothing`]).
//!
//! A placed family (`family.instance`, [`crate::families`], job 6.4) is hosted the same way, on a
//! layered wall, and is seated in it by [`seat`]: its insertion point (the middle of its opening)
//! `along` the wall's line from its start, on the wall's centre plane (the frames of the library's
//! doors and windows are centred on the family's `y = 0`), its origin `up` from the wall's base;
//! and turned about its z axis so that its `+y` points out of the face it is hosted on and the
//! turn is a turn, never a mirror. On a wall along x or y the turn is by quarter turns
//! ([`families::TURN_ARG`], written into the recipe a builder is handed, derived and never
//! stored), its place to the nearest millimetre, as a placement holds it; the opening its wall
//! cuts is cut where the family then is, so the two agree exactly.
//!
//! **A wall at any angle** (piece A83; why: the decision note
//! `projects/spare-construct/notes/CON-A4-F3-P1-any-angle.md`). Everything hosted on a layered wall
//! whose line runs along neither axis is placed in the wall's own frame: `a` along its line from
//! its start, `s` square to it (to its left), up from its base, each a whole number of grid steps
//! worked out exactly (a door's box from the side it is flush with, a plain opening through the
//! wall's thickness, a family's origin on the centre plane). A frame point lands in plan at
//! `start + (a * d + s * d') / |d|`, `d` the line's direction and `d'` it turned a quarter to the
//! left, each coordinate rounded once to the nearest grid step (construct-families'
//! [`Seat`](construct_families::evaluate::Seat)): the same one rounding the wall's own layer faces
//! take ([`crate::wall_plan`]). [`seat`] hands the builder each such element with its seat
//! ([`SEAT_ARG`], derived and never stored): the wall's start from the element's placement, the way
//! its own x runs (the wall's direction, or its opposite for a family facing the line's right) and
//! its origin in that frame; its placement is the nearest whole millimetre to its origin, a
//! reference for its record and its bounds only. Its own shape and the opening its wall cuts for it
//! are both worked out from that one frame, every corner the nearest grid step to its true place
//! (within half a step, 78.125 nm, on each axis), so the door stands in its hole as the grid
//! allows, never a millimetre apart. A wall along x or y hosts as it always has, byte for byte; no
//! seat is written for it. A family whose recipe is hosted on a face (a wall cabinet, a basin:
//! [`families::sits_on_face`]) is seated on that side's face instead: its origin on the face, so
//! its back is against the wall and its `+y` out into the room, and the wall cuts nothing for it. A
//! family that is hosted on nothing is not seated here: it stands where its own record puts it
//! ([`crate::families`]).
//!
//! **A family on a floor or a ceiling** (piece A146, job 14.17; [`Hosting::AtPoint`]). A family
//! whose recipe is hosted on a floor (a floor waste) sits on the top face of a floor, and one
//! hosted on a ceiling (a recessed light) on the underside of a floor or a ceiling. Its record
//! names that face by one face reference, as a door names its side, and holds where its origin is
//! in its host's own frame in plan, [`X_KEY`] and [`Y_KEY`] (stored lengths, whole millimetres as
//! a placement is), and its turn about its z axis, as a family that stands on a level holds it
//! ([`families::TURN_KEY`]). [`seat`] puts its origin at that point on that face: `z = 0` on the
//! top face and `z` the host's whole thickness below it on the underside, its z up either way, so
//! it moves with its host and its record is not rewritten. Its host cuts from its layers what its
//! voids reach (the kernel's floor builder). Interim: a sloped floor and a shape-edited one are
//! not hosts yet (`ShapedFloorCut`, the interim register's floor row): the point under a family
//! on a slope is not on the slope's grid, and their layers are not cut yet.

use crate::families;
use crate::seating;
pub use crate::seating::{SEAT_ARG, noun, seat_of, unseated, with_seat};
use crate::wall_plan::{self, Axis, Layered};
use construct_families::Turn;
use construct_model::element::{Element, Placement, Reference, Want};
use construct_model::geometry::{Edition, FaceName, GeometryError, Recipe};
use construct_params::{Length, Value};
use kit_core::Id;

/// The `props` key of a hosted element's offset along its host's face.
pub const ALONG_KEY: &str = "@host.along";
/// The `props` key of a hosted element's offset up its host's face.
pub const UP_KEY: &str = "@host.up";
/// The `props` key of where a family on a floor or a ceiling stands along its host's x axis.
pub const X_KEY: &str = "@host.x";
/// The `props` key of where a family on a floor or a ceiling stands along its host's y axis.
pub const Y_KEY: &str = "@host.y";
/// The roles of the faces of a floor or a ceiling a family sits on: the top for one hosted on a
/// floor, the underside for one hosted on a ceiling.
pub const FLOOR_FACES: [&str; 2] = ["top", "bottom"];
/// The kind of reference a hosted element names its host's face by.
pub const FACE_KIND: &str = "face";
/// The old box wall's operation, which hosts.
pub const HOST_OP: &str = "wall.straight";
/// Every operation that hosts: the old box wall, the layered wall, the curved wall and the
/// stacked wall.
pub const HOST_OPS: [&str; 4] = [HOST_OP, wall_plan::OP, crate::arc::OP, crate::stack::OP];
/// The faces of a host an element may sit on, by role.
pub const SIDES: [&str; 2] = ["exterior", "interior"];
/// The operation of an older record that is hosted by position.
const OPENING_OP: &str = "door.single";
/// The owner of Spare Construct's own operations.
const OWN: &str = "construct";

/// How an element is hosted, as its record says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hosting {
    /// On a face of its host at an offset along it and up it: it moves with its host.
    OnFace {
        /// The host element.
        host: Id,
        /// The host's face, by its persistent name.
        face: String,
        /// How far along the face from the host's start.
        along: Length,
        /// How far up the face from the host's base.
        up: Length,
    },
    /// An older record: a door with a face reference and no offsets, placed by its position.
    ByPosition {
        /// The host element.
        host: Id,
        /// The host's face, by its persistent name.
        face: String,
    },
    /// An opening through a floor (construct-openings' `opening.floor`): a reference to its
    /// floor's top face and no offsets. Its outline is drawn in its floor's own frame, so it sits
    /// where its floor does and moves with it.
    InPlan {
        /// The floor.
        host: Id,
        /// The floor's top face, by its persistent name.
        face: String,
    },
    /// A placed family on a floor or a ceiling: on its host's top face or its underside, its
    /// origin at a point in its host's own frame in plan.
    AtPoint {
        /// The floor or the ceiling.
        host: Id,
        /// The face it sits on, by its persistent name.
        face: String,
        /// Where its origin is along its host's x axis.
        x: Length,
        /// Where its origin is along its host's y axis.
        y: Length,
    },
}

impl Hosting {
    /// The host element.
    #[must_use]
    pub fn host(&self) -> &Id {
        match self {
            Hosting::OnFace { host, .. }
            | Hosting::ByPosition { host, .. }
            | Hosting::InPlan { host, .. }
            | Hosting::AtPoint { host, .. } => host,
        }
    }

    /// The host's face, by its persistent name.
    #[must_use]
    pub fn face(&self) -> &str {
        match self {
            Hosting::OnFace { face, .. }
            | Hosting::ByPosition { face, .. }
            | Hosting::InPlan { face, .. }
            | Hosting::AtPoint { face, .. } => face,
        }
    }
}

/// How `element` is hosted, if it is.
///
/// # Errors
///
/// Why its record does not read as hosted, in words: one offset without the other, an offset that
/// is not a stored length, or offsets with no face, or more than one, to sit on; the same of a
/// point ([`X_KEY`], [`Y_KEY`]), and a point and offsets both.
pub fn read(element: &Element) -> Result<Option<Hosting>, String> {
    let faces: Vec<&Reference> = element
        .references
        .iter()
        .filter(|r| r.kind == FACE_KIND && r.doc.is_none())
        .collect();
    let name = &element.name;
    let (along, up) = (element.props.get(ALONG_KEY), element.props.get(UP_KEY));
    let (x, y) = (element.props.get(X_KEY), element.props.get(Y_KEY));
    let one_face = || match faces.as_slice() {
        [face] => Ok((face.element.clone(), face.name.clone())),
        _ => Err(format!(
            "{name}: a hosted element names one face of its host, not {}",
            faces.len()
        )),
    };
    let length = |key: &str, text: &str| match Value::from_stored(text) {
        Some(Value::Length(length)) => Ok(length),
        _ => Err(format!("{name}: {key} is {text}, not a stored length")),
    };
    if x.is_some() || y.is_some() {
        if along.is_some() || up.is_some() {
            return Err(format!(
                "{name}: it is written as at a point on its host and at offsets on its face, not \
                 one of the two"
            ));
        }
        let (Some(x), Some(y)) = (x, y) else {
            return Err(format!("{name}: its point on its host is half written"));
        };
        let (host, face) = one_face()?;
        return Ok(Some(Hosting::AtPoint {
            host,
            face,
            x: length(X_KEY, x)?,
            y: length(Y_KEY, y)?,
        }));
    }
    if along.is_none() && up.is_none() {
        let own = element.recipe.owner == OWN;
        let opening = own && element.recipe.op == OPENING_OP;
        let in_plan = own && element.recipe.op == construct_openings::FLOOR_OP;
        return Ok(match faces.first() {
            Some(face) if opening => Some(Hosting::ByPosition {
                host: face.element.clone(),
                face: face.name.clone(),
            }),
            Some(face) if in_plan => Some(Hosting::InPlan {
                host: face.element.clone(),
                face: face.name.clone(),
            }),
            _ => None,
        });
    }
    let (Some(along), Some(up)) = (along, up) else {
        return Err(format!("{name}: its offset on its host is half written"));
    };
    let (host, face) = one_face()?;
    Ok(Some(Hosting::OnFace {
        host,
        face,
        along: length(ALONG_KEY, along)?,
        up: length(UP_KEY, up)?,
    }))
}

/// Whether an element of `recipe` hosts: a wall, old box or layered ([`HOST_OPS`]).
#[must_use]
pub fn is_host(recipe: &Recipe) -> bool {
    recipe.owner == OWN && HOST_OPS.contains(&recipe.op.as_str())
}

/// The element `element` is hosted on, if its record reads as hosted.
#[must_use]
pub fn host_of(element: &Element) -> Option<Id> {
    read(element)
        .ok()
        .flatten()
        .map(|hosting| hosting.host().clone())
}

/// Writes `element` as hosted on `face` of `host` at `along` and `up`: its one face reference and
/// its two offsets. Its other references and `props` stay.
pub fn write(element: &mut Element, host: &Id, face: &FaceName, along: Length, up: Length) {
    on_face(element, host, face);
    element
        .props
        .insert(ALONG_KEY.to_owned(), Value::Length(along).stored());
    element
        .props
        .insert(UP_KEY.to_owned(), Value::Length(up).stored());
}

/// Writes `element`, a floor opening, as in the plan of the floor `host`, on its top face `face`:
/// its one face reference, and no offsets. Its other references and `props` stay.
pub fn write_in_plan(element: &mut Element, host: &Id, face: &FaceName) {
    on_face(element, host, face);
}

/// Writes `element`, a placed family, as on `face` of the floor or ceiling `host` with its origin
/// at `x` and `y` in its host's frame ([`Hosting::AtPoint`]): its one face reference and its
/// point. Its other references and `props` stay, its turn among them.
pub fn write_at_point(element: &mut Element, host: &Id, face: &FaceName, x: Length, y: Length) {
    on_face(element, host, face);
    element
        .props
        .insert(X_KEY.to_owned(), Value::Length(x).stored());
    element
        .props
        .insert(Y_KEY.to_owned(), Value::Length(y).stored());
}

/// `element`'s one face reference made `face` of `host`, and every offset and point it held taken
/// away: what each way of writing it as hosted starts from.
fn on_face(element: &mut Element, host: &Id, face: &FaceName) {
    element
        .references
        .retain(|r| !(r.kind == FACE_KIND && r.doc.is_none()));
    for key in [ALONG_KEY, UP_KEY, X_KEY, Y_KEY] {
        element.props.remove(key);
    }
    element.references.push(Reference {
        doc: None,
        element: host.clone(),
        name: face.name.clone(),
        kind: FACE_KIND.to_owned(),
        want: Want::Carrier,
        signature: Some(face.role.clone()),
    });
}

/// The face of `host` named `face`, under `edition`, if it is a side an element may sit on.
///
/// # Errors
///
/// Why not, in words: the host's faces cannot be named, or that face is not one of its sides.
pub fn side(edition: &Edition, host: &Recipe, face: &str) -> Result<FaceName, String> {
    let names = crate::face_names(edition, host).map_err(|e| e.message)?;
    names
        .into_iter()
        .find(|n| n.name == face && SIDES.contains(&n.role.as_str()))
        .ok_or_else(|| {
            format!(
                "the face {face} is not one of its sides; an element sits on a wall's {} or its {}",
                SIDES[0], SIDES[1]
            )
        })
}

/// The side of `host` whose role is `role` (`exterior` or `interior`), under `edition`.
///
/// # Errors
///
/// Why not, in words: the host's faces cannot be named, or the role is not one of its sides.
pub fn side_by_role(edition: &Edition, host: &Recipe, role: &str) -> Result<FaceName, String> {
    let names = crate::face_names(edition, host).map_err(|e| e.message)?;
    names
        .into_iter()
        .find(|n| n.role == role && SIDES.contains(&n.role.as_str()))
        .ok_or_else(|| {
            format!(
                "{role} is not one of its sides; an element sits on a wall's {} or its {}",
                SIDES[0], SIDES[1]
            )
        })
}

/// Where `hosted` sits in `host`'s frame, in whole millimetres: what a builder is handed with the
/// host. `host_recipe` and `hosted_recipe` are their recipes as built, each parameter filled, and
/// `edition` is the document's, which names the host's faces.
///
/// # Errors
///
/// A [`GeometryError`] naming the hosted element: `NotAHost` (only a `wall.straight` hosts on a
/// face), `NotASide` (its face is not one of its host's sides), `MissingArgument` (a thickness
/// that is not whole millimetres), `NotWholeMillimetres` (an offset finer than a placement holds),
/// `TooBig` (beyond a 64-bit number of millimetres).
pub fn at(
    edition: &Edition,
    host: &Element,
    host_recipe: &Recipe,
    hosted: &Element,
    hosted_recipe: &Recipe,
    hosting: &Hosting,
) -> Result<Placement, GeometryError> {
    seat(edition, host, host_recipe, hosted, hosted_recipe, hosting).map(|(at, _)| at)
}

/// Where `hosted` sits in `host`'s frame ([`at`]), and its recipe as its host's builder is handed
/// it: a placed family's with its turn ([`families::TURN_ARG`]), anything else's as it is.
///
/// On a layered wall at an angle the recipe carries its seat ([`SEAT_ARG`], this module's header),
/// a placed family's in place of a turn; a seat or a turn a stored record holds is never handed
/// on.
///
/// # Errors
///
/// As [`at`]; for a placed family also `NotAHost` on the old box wall (a family is hosted on a
/// layered wall).
#[allow(
    clippy::too_many_lines,
    reason = "every way an element is seated on its host, in the order its record is read"
)]
pub fn seat(
    edition: &Edition,
    host: &Element,
    host_recipe: &Recipe,
    hosted: &Element,
    hosted_recipe: &Recipe,
    hosting: &Hosting,
) -> Result<(Placement, Recipe), GeometryError> {
    let key = hosted.id.as_str();
    let what = noun(hosted_recipe);
    // What is derived is never read from a record: its seat is the host's to give.
    let mut stored = hosted_recipe.clone();
    stored.args.remove(SEAT_ARG);
    let hosted_recipe = &stored;
    let refuse = |code: &str, why: String| GeometryError {
        code: code.to_owned(),
        message: format!("{what} {key}: {why}"),
    };
    let too_big = || refuse("TooBig", "it is too far from its host".to_owned());
    let (along, up, face) = match hosting {
        Hosting::ByPosition { .. } => {
            let less = |a: i64, b: i64| a.checked_sub(b).ok_or_else(too_big);
            let (own, host) = (hosted.placement, host.placement);
            let at = Placement {
                x: less(own.x, host.x)?,
                y: less(own.y, host.y)?,
                z: less(own.z, host.z)?,
            };
            return Ok((at, hosted_recipe.clone()));
        }
        Hosting::InPlan { .. } => {
            if !crate::floor_plan::is_floor(host_recipe) {
                return Err(refuse(
                    "NotAHost",
                    format!(
                        "{} is a {}, not a floor: an opening drawn in plan is hosted on a floor",
                        host.name, host_recipe.op
                    ),
                ));
            }
            return Ok((Placement { x: 0, y: 0, z: 0 }, hosted_recipe.clone()));
        }
        Hosting::AtPoint { face, x, y, .. } => {
            let on = OnFloor {
                host,
                host_recipe,
                face,
                at: [*x, *y],
            };
            return on_floor(edition, &on, hosted, hosted_recipe, &refuse);
        }
        Hosting::OnFace {
            along, up, face, ..
        } => (*along, *up, face),
    };
    if !is_host(host_recipe) {
        return Err(refuse(
            "NotAHost",
            format!(
                "{} is a {}, not a wall: only a {} or a {} hosts",
                host.name, host_recipe.op, HOST_OPS[0], HOST_OPS[1]
            ),
        ));
    }
    let role = side(edition, host_recipe, face).map_err(|why| refuse("NotASide", why))?;
    if construct_curtain::is_system(hosted_recipe) {
        return system_on_layered(host, host_recipe, hosted_recipe, &role.role, &refuse);
    }
    if construct_curtain::is_embedded(hosted_recipe) {
        return curtain_on_layered(host, host_recipe, hosted_recipe, along, up, &refuse);
    }
    if crate::arc::is_arc(host_recipe) {
        let wall = crate::arc::ArcWall::of(host_recipe).map_err(|e| refuse(&e.code, e.message))?;
        return crate::arc::seat::seat_on_arc(&wall, key, hosted_recipe, &role.role, along, up);
    }
    // A stacked wall seats what it hosts in the part it stands in ([`crate::stack::Stacked::host`]).
    let layered = |recipe: &Recipe| -> Result<Layered, GeometryError> {
        if crate::stack::is_stacked(recipe) {
            crate::stack::Stacked::of(recipe)?.host(up.steps())
        } else {
            Layered::of(recipe)
        }
    };
    let walled = wall_plan::is_layered(host_recipe) || crate::stack::is_stacked(host_recipe);
    if families::is_instance(hosted_recipe) {
        if !walled {
            return Err(refuse(
                "NotAHost",
                format!(
                    "{} is a {}: a family is hosted only on a {} or a {}",
                    host.name,
                    host_recipe.op,
                    wall_plan::OP,
                    crate::stack::OP
                ),
            ));
        }
        let wall = layered(host_recipe).map_err(|e| refuse(&e.code, e.message))?;
        let Some(axis) = wall.plan.axis() else {
            return seating::seat_at_angle(&wall, key, hosted_recipe, &role.role, along, up);
        };
        let on_face = families::sits_on_face(&*families::baked(), hosted_recipe);
        let (at, turn) = family_on_layered(&wall, axis, &role, along, up, on_face, &refuse)?;
        return Ok((at, families::turned(hosted_recipe, turn)));
    }
    if walled {
        let wall = layered(host_recipe).map_err(|e| refuse(&e.code, e.message))?;
        let Some(axis) = wall.plan.axis() else {
            return seating::seat_at_angle(&wall, key, hosted_recipe, &role.role, along, up);
        };
        let at = on_layered(
            &wall,
            axis,
            hosted,
            hosted_recipe,
            &role,
            along,
            up,
            &refuse,
        )?;
        return Ok((at, hosted_recipe.clone()));
    }
    let whole = |recipe: &Recipe, arg: &str| {
        recipe
            .args
            .get(arg)
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| {
                refuse(
                    "MissingArgument",
                    format!("{arg} must be a whole number of millimetres"),
                )
            })
    };
    let thickness = whole(host_recipe, "thickness")?;
    // A plain opening goes through the whole wall, so it is as thick as its wall.
    let own = if construct_openings::is_wall_opening(hosted_recipe) {
        thickness
    } else {
        whole(hosted_recipe, "thickness")?
    };
    let mm = |what: &str, length: Length| {
        length.whole_mm().ok_or_else(|| {
            refuse(
                "NotWholeMillimetres",
                format!(
                    "its offset {what} its host's face, {length}, is not a whole number of \
                     millimetres, as every placement is"
                ),
            )
        })
    };
    let (along, up) = (mm("along", along)?, mm("up", up)?);
    let flush = thickness.checked_sub(own).ok_or_else(too_big)?;
    let along_y = host_recipe
        .args
        .get("axis")
        .and_then(serde_json::Value::as_str)
        == Some("y");
    // Along x the exterior is the side at y = 0; along y, the side at x = the wall's thickness.
    let across = match (role.role.as_str(), along_y) {
        ("exterior", false) | ("interior", true) => 0,
        _ => flush,
    };
    let at = if along_y {
        Placement {
            x: across,
            y: along,
            z: up,
        }
    } else {
        Placement {
            x: along,
            y: across,
            z: up,
        }
    };
    Ok((at, hosted_recipe.clone()))
}

/// The code of the refusal of a family put on a sloped or a shape-edited floor: the code the
/// kernel's floor builder refuses a cut through one with (the interim register's floor rows).
pub const SHAPED_HOST: &str = crate::kernel::SHAPED_FLOOR_CUT;

/// A floor or a ceiling, and the point on one of its faces a family is put at.
struct OnFloor<'a> {
    host: &'a Element,
    host_recipe: &'a Recipe,
    face: &'a str,
    at: [Length; 2],
}

/// Where a placed family on a floor or a ceiling sits in its host's frame ([`Hosting::AtPoint`],
/// this module's header), and its recipe turned as its record says: its origin at its point, on
/// the host's top face (`z = 0`) for a family hosted on a floor, on its underside (the host's
/// whole thickness under it) for one hosted on a ceiling.
fn on_floor(
    edition: &Edition,
    on: &OnFloor<'_>,
    hosted: &Element,
    hosted_recipe: &Recipe,
    refuse: &impl Fn(&str, String) -> GeometryError,
) -> Result<(Placement, Recipe), GeometryError> {
    let (host, host_recipe, face) = (on.host, on.host_recipe, on.face);
    if !crate::floor_plan::is_floor(host_recipe) {
        return Err(refuse(
            "NotAHost",
            format!(
                "{} is a {}, not a floor or a ceiling: a family is put at a point only on a floor \
                 or a ceiling",
                host.name, host_recipe.op
            ),
        ));
    }
    if !families::is_instance(hosted_recipe) {
        return Err(refuse(
            "NotAHost",
            format!("only a placed family is put at a point on {}", host.name),
        ));
    }
    let ceiling = host_recipe.op == crate::floor_plan::CEILING_OP;
    let wants = match families::hosting_of(&*families::baked(), hosted_recipe)
        .map_err(|e| refuse(&e.code, e.message))?
    {
        construct_families::Hosting::Floor if !ceiling => FLOOR_FACES[0],
        construct_families::Hosting::Ceiling => FLOOR_FACES[1],
        construct_families::Hosting::Floor => {
            return Err(refuse(
                "NotAHost",
                format!(
                    "{} is a ceiling: a family hosted on a floor sits on the top of a floor",
                    host.name
                ),
            ));
        }
        _ => {
            return Err(refuse(
                "NotAHost",
                "its family is hosted on neither a floor nor a ceiling, so it is not put at a \
                 point on one"
                    .to_owned(),
            ));
        }
    };
    let names = crate::face_names(edition, host_recipe).map_err(|e| refuse(&e.code, e.message))?;
    if !names.iter().any(|n| n.name == face && n.role == wants) {
        let which = if wants == FLOOR_FACES[0] {
            "a family hosted on a floor sits on its host's top"
        } else {
            "a family hosted on a ceiling sits on its host's underside"
        };
        return Err(refuse(
            "NotASide",
            format!(
                "the face {face} is not {}'s {wants} face: {which}",
                host.name
            ),
        ));
    }
    let plan =
        crate::floor_plan::FloorPlan::of(host_recipe).map_err(|e| refuse(&e.code, e.message))?;
    if !plan.tops.is_empty() || !plan.faces.is_empty() {
        return Err(refuse(
            SHAPED_HOST,
            format!(
                "{} is sloped or its shape is edited, and a family is not put on such a floor yet: \
                 put it on a flat one",
                host.name
            ),
        ));
    }
    let whole = |what: &str, length: Length| {
        length.whole_mm().ok_or_else(|| {
            refuse(
                "NotWholeMillimetres",
                format!("{what} is {length}, not a whole number of millimetres, as a placement is"),
            )
        })
    };
    let [x, y] = on.at;
    let z = if wants == FLOOR_FACES[0] {
        0
    } else {
        let total = plan
            .total()
            .map(Length::from_steps)
            .ok_or_else(|| refuse("TooBig", "its host is too thick".to_owned()))?;
        whole("its host's thickness", total)?
            .checked_neg()
            .ok_or_else(|| refuse("TooBig", "its host is too thick".to_owned()))?
    };
    let turn = families::Heading::read(hosted)
        .and_then(families::Heading::quarter_turn)
        .map_err(|why| refuse("BadTurn", why))?;
    Ok((
        Placement {
            x: whole("its point's x", x)?,
            y: whole("its point's y", y)?,
            z,
        },
        families::turned(hosted_recipe, turn),
    ))
}

/// Where an embedded curtain wall stands in its layered host (its filled recipe), `along` the
/// host's reference line from its start and `up` from its base: its frame's origin `up` above the
/// host's base, and its recipe with the line it stands on, from the point `along` the host's line
/// for its own length the way the host runs, in grid steps of the host's frame.
fn curtain_on_layered(
    host: &Element,
    host_recipe: &Recipe,
    hosted_recipe: &Recipe,
    along: Length,
    up: Length,
    refuse: &impl Fn(&str, String) -> GeometryError,
) -> Result<(Placement, Recipe), GeometryError> {
    if !wall_plan::is_layered(host_recipe) {
        return Err(refuse(
            "NotAHost",
            format!(
                "{} is a {}: a curtain wall is embedded only in a {}",
                host.name,
                host_recipe.op,
                wall_plan::OP
            ),
        ));
    }
    let wall = Layered::of(host_recipe).map_err(|e| refuse(&e.code, e.message))?;
    let axis = wall.plan.axis().ok_or_else(|| {
        refuse(
            "NotAHost",
            format!(
                "{} runs at an angle: a curtain wall is embedded only in a wall along x or y, as \
                 a plain opening is",
                host.name
            ),
        )
    })?;
    let z = up.whole_mm().ok_or_else(|| {
        refuse(
            "NotWholeMillimetres",
            format!(
                "its offset up its host's face, {up}, is not a whole number of millimetres, as \
                 every placement is"
            ),
        )
    })?;
    let own = construct_curtain::embedded_length(hosted_recipe)
        .map_err(|e| refuse("BadCurtain", e.to_string()))?;
    let too_big = || refuse("TooBig", "it is too far from its host".to_owned());
    let [ux, uy] = axis.unit();
    let [sx, sy] = wall.plan.start();
    let at = |distance: i64| -> Result<[Length; 2], GeometryError> {
        let x = distance
            .checked_mul(ux)
            .and_then(|d| d.checked_add(sx))
            .ok_or_else(too_big)?;
        let y = distance
            .checked_mul(uy)
            .and_then(|d| d.checked_add(sy))
            .ok_or_else(too_big)?;
        Ok([Length::from_steps(x), Length::from_steps(y)])
    };
    let end = along.checked_add(own).ok_or_else(too_big)?;
    let seated = construct_curtain::with_line(hosted_recipe, at(along.steps())?, at(end.steps())?)
        .map_err(|e| refuse("BadCurtain", e.to_string()))?;
    Ok((Placement { x: 0, y: 0, z }, seated))
}

/// Where a curtain system on a face of a layered wall (its filled recipe) stands (CON-A4-F6-P2,
/// piece A124): at its host's base, its recipe with the line it stands on and its height. Its line
/// is the face of the side `role` as the wall's joints shape it ([`Layered::joined_face`], the
/// faces the wall's own body has), run so that walking along it the side away from the wall is
/// on its right, as a curtain wall's exterior is: from the host's start to its end where that
/// face is right of the other (an exterior face, the wall not flipped), else from its end to its
/// start. Its height is its host's. It cuts nothing. A wall at an angle has its face's ends
/// rounded once to the grid, as its own layers' are.
fn system_on_layered(
    host: &Element,
    host_recipe: &Recipe,
    hosted_recipe: &Recipe,
    role: &str,
    refuse: &impl Fn(&str, String) -> GeometryError,
) -> Result<(Placement, Recipe), GeometryError> {
    if !wall_plan::is_layered(host_recipe) {
        return Err(refuse(
            "NotAHost",
            format!(
                "{} is a {}: a curtain system stands on the face of a {}",
                host.name,
                host_recipe.op,
                wall_plan::OP
            ),
        ));
    }
    let wall = Layered::of(host_recipe).map_err(|e| refuse(&e.code, e.message))?;
    let (exterior, interior) = wall.outer();
    let (offset, other) = match role {
        "exterior" => (exterior, interior),
        "interior" => (interior, exterior),
        other => {
            return Err(refuse(
                "NotASide",
                format!(
                    "{other} is not a side of {}: exterior or interior",
                    host.name
                ),
            ));
        }
    };
    let [start, end] = wall.joined_face(offset)?;
    let (start, end) = if offset < other {
        (end, start)
    } else {
        (start, end)
    };
    let at = |[x, y]: [i64; 2]| [Length::from_steps(x), Length::from_steps(y)];
    let seated = construct_curtain::with_face(
        hosted_recipe,
        at(start),
        at(end),
        Length::from_steps(wall.height),
    )
    .map_err(|e| refuse("BadCurtain", e.to_string()))?;
    Ok((Placement { x: 0, y: 0, z: 0 }, seated))
}

/// Whether `recipe` is one its host is handed nothing of: a curtain system on its face cuts
/// nothing and asks nothing of it (CON-A4-F6-P2).
#[must_use]
pub fn cuts_nothing(recipe: &Recipe) -> bool {
    construct_curtain::is_system(recipe)
}

/// What an embedded curtain wall cuts in its host, as its host's builder is handed it: the plain
/// opening (construct-openings' `opening.wall`) of its own length by its height, along its host's
/// axis, and where that sits in the host's frame ([`seat`] of that opening, so it sits as a plain
/// opening hosted the same way does). `None` for anything else hosted, which is handed as
/// [`seat`] seats it.
///
/// # Errors
///
/// As [`seat`]; `NotAHost` for a host that is not a layered wall along x or y; `BadCurtain` for a
/// curtain wall whose length or height does not read, or is no size.
pub fn cut_of(
    edition: &Edition,
    host: &Element,
    host_recipe: &Recipe,
    hosted: &Element,
    hosted_recipe: &Recipe,
    hosting: &Hosting,
) -> Result<Option<(Placement, Recipe)>, GeometryError> {
    if !construct_curtain::is_embedded(hosted_recipe) {
        return Ok(None);
    }
    let key = hosted.id.as_str();
    let refuse = |code: &str, why: String| GeometryError {
        code: code.to_owned(),
        message: format!("curtain wall {key}: {why}"),
    };
    let along_y = if wall_plan::is_layered(host_recipe) {
        Layered::of(host_recipe)
            .map_err(|e| refuse(&e.code, e.message))?
            .plan
            .axis()
            .map(|axis| axis.index() == 1)
    } else {
        None
    }
    .ok_or_else(|| {
        refuse(
            "NotAHost",
            format!(
                "{} is not a layered wall along x or y, which is all a curtain wall is \
                 embedded in",
                host.name
            ),
        )
    })?;
    let size = (|| {
        Ok::<_, construct_curtain::CurtainError>((
            construct_curtain::embedded_length(hosted_recipe)?,
            construct_curtain::height_of(hosted_recipe)?,
        ))
    })();
    let (width, height) = size.map_err(|e| refuse("BadCurtain", e.to_string()))?;
    let opening = construct_openings::WallOpening::new(
        &construct_openings::Named::opening(key),
        width,
        height,
        along_y,
    )
    .map_err(|e| refuse("BadCurtain", e.to_string()))?;
    let recipe = opening.recipe();
    let (at, recipe) = seat(edition, host, host_recipe, hosted, &recipe, hosting)?;
    Ok(Some((at, recipe)))
}

/// Where a placed family sits on the side `role` of a layered wall `wall` running along `axis`,
/// `along` its line from its start to the family's insertion point and `up` from its base, in
/// whole millimetres in the wall's frame, and how far it is turned: its origin on the wall's
/// centre plane (a family that cuts an opening) or on the side's face (`on_face`: a family that
/// hangs against the wall and cuts nothing), its `+y` out of that side, its `+x` a quarter turn
/// clockwise from that (so the family is turned, never mirrored). Each coordinate is the nearest
/// millimetre, as a placement holds it.
fn family_on_layered(
    wall: &Layered,
    axis: Axis,
    role: &FaceName,
    along: Length,
    up: Length,
    on_face: bool,
    refuse: &impl Fn(&str, String) -> GeometryError,
) -> Result<(Placement, Turn), GeometryError> {
    let whole = |what: &str, length: Length| {
        length.whole_mm().ok_or_else(|| {
            refuse(
                "NotWholeMillimetres",
                format!(
                    "its offset {what} its host's face, {length}, is not a whole number of \
                     millimetres, as every placement is"
                ),
            )
        })
    };
    let up = whole("up", up)?;
    whole("along", along)?;
    let too_big = || refuse("TooBig", "it is too far from its host".to_owned());
    let (exterior, interior) = wall.outer();
    // Across the wall the origin is on the centre plane, to a whole step (half a step at most
    // from it, far under a millimetre), or on the face the family hangs against.
    let centre = if on_face {
        if role.role == "interior" {
            interior
        } else {
            exterior
        }
    } else {
        exterior
            .checked_add(interior)
            .map(|twice| twice.div_euclid(2))
            .ok_or_else(too_big)?
    };
    let [ux, uy] = axis.unit();
    let right = [uy, ux.checked_neg().ok_or_else(too_big)?];
    // The exterior is on the line's right as drawn, on its left when the wall is flipped.
    let outward_of_exterior: i64 = if exterior > interior { 1 } else { -1 };
    let outward = if role.role == "interior" {
        outward_of_exterior.checked_neg().ok_or_else(too_big)?
    } else {
        outward_of_exterior
    };
    let [nx, ny] = right.map(|c| c.saturating_mul(outward));
    let turn =
        Turn::taking_x_to([ny, nx.checked_neg().ok_or_else(too_big)?]).ok_or_else(too_big)?;
    let start = wall.plan.start();
    let mut origin = [0_i64; 2];
    for (slot, ((s, u), r)) in origin.iter_mut().zip(start.iter().zip([ux, uy]).zip(right)) {
        let point = along
            .steps()
            .checked_mul(u)
            .and_then(|a| centre.checked_mul(r).and_then(|c| a.checked_add(c)))
            .and_then(|d| d.checked_add(*s))
            .ok_or_else(too_big)?;
        *slot = wall_plan::nearest_mm(point).0;
    }
    let [x, y] = origin;
    Ok((Placement { x, y, z: up }, turn))
}

/// Where an element sits on the side `role` of a layered wall (its filled recipe `wall`), `along`
/// its line from its start and `up` from its base: its box's lowest corner in the wall's frame,
/// in whole millimetres. Along the line it starts `along` from the wall's start the way the wall
/// runs (so on a wall running toward -x its box ends there); across, it is flush with that side
/// and reaches toward the other; each to the nearest millimetre, as a placement holds it, since a
/// layer face need not lie on one (the opening it cuts reaches 100 mm past both sides, so this
/// moves no face of the opening across the wall). A wall at an angle hosts through [`seating::seat_at_angle`].
#[allow(
    clippy::too_many_arguments,
    reason = "the host and the hosted element with its filled recipe, and where it sits"
)]
fn on_layered(
    wall: &Layered,
    axis: Axis,
    hosted: &Element,
    hosted_recipe: &Recipe,
    role: &FaceName,
    along: Length,
    up: Length,
    refuse: &impl Fn(&str, String) -> GeometryError,
) -> Result<Placement, GeometryError> {
    let too_big = || refuse("TooBig", "it is too far from its host".to_owned());
    let (width, own) = seating::size_in(wall, hosted.id.as_str(), hosted_recipe, refuse)?;
    let whole = |what: &str, length: Length| {
        length.whole_mm().ok_or_else(|| {
            refuse(
                "NotWholeMillimetres",
                format!(
                    "its offset {what} its host's face, {length}, is not a whole number of \
                     millimetres, as every placement is"
                ),
            )
        })
    };
    let up = whole("up", up)?;
    whole("along", along)?;
    let (exterior, interior) = wall.outer();
    let (on, other) = if role.role == "interior" {
        (interior, exterior)
    } else {
        (exterior, interior)
    };
    let (a, c) = (axis.index(), usize::from(axis.index() == 0));
    let pick = |v: [i64; 2], i: usize| v.get(i).copied().unwrap_or_default();
    let start = wall.plan.start();
    let [ux, uy] = axis.unit();
    // The right of the line, across it: (uy, -ux); its component on the across axis.
    let right = pick([uy, ux.checked_neg().unwrap_or_default()], c);
    let add = |p: i64, q: i64| p.checked_add(q).ok_or_else(too_big);
    let times = |p: i64, q: i64| p.checked_mul(q).ok_or_else(too_big);
    let low_along = if pick(axis.unit(), a) > 0 {
        add(pick(start, a), along.steps())?
    } else {
        add(pick(start, a), times(add(along.steps(), width)?, -1)?)?
    };
    let face = add(pick(start, c), times(on, right)?)?;
    let back = add(pick(start, c), times(other, right)?)?;
    let low_across = if back > face {
        face
    } else {
        face.checked_sub(own).ok_or_else(too_big)?
    };
    let mut plan = [0_i64; 2];
    for (axis, value) in [(a, low_along), (c, low_across)] {
        if let Some(slot) = plan.get_mut(axis) {
            *slot = wall_plan::nearest_mm(value).0;
        }
    }
    let [x, y] = plan;
    Ok(Placement { x, y, z: up })
}

/// Where an element at `at` in the frame of a host placed at `host` sits in the model.
///
/// # Errors
///
/// `TooBig` when that is beyond a 64-bit number of millimetres.
pub fn in_model(host: Placement, at: Placement) -> Result<Placement, GeometryError> {
    let add = |a: i64, b: i64| {
        a.checked_add(b).ok_or_else(|| GeometryError {
            code: "TooBig".to_owned(),
            message: "a hosted element is beyond the model's reach".to_owned(),
        })
    };
    Ok(Placement {
        x: add(host.x, at.x)?,
        y: add(host.y, at.y)?,
        z: add(host.z, at.z)?,
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::arithmetic_side_effects,
        reason = "test code"
    )]

    use super::*;
    use crate::stand_in::Boxes;
    use construct_model::geometry::Geometry;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn i(text: &str) -> Id {
        Id::parse(text).unwrap()
    }

    fn element(id: &str, op: &str, args: serde_json::Value, at: [i64; 3]) -> Element {
        Element {
            id: i(id),
            document: i("doc"),
            kind: "door".to_owned(),
            name: id.to_owned(),
            level: 1,
            placement: Placement {
                x: at[0],
                y: at[1],
                z: at[2],
            },
            recipe: Recipe::construct(op, serde_json::from_value(args).unwrap()),
            props: BTreeMap::new(),
            references: Vec::new(),
        }
    }

    fn wall(axis: &str) -> Element {
        let args = json!({ "length": 4000, "thickness": 200, "height": 2700, "axis": axis });
        element("W-1", "wall.straight", args, [1000, 2000, 0])
    }

    fn door() -> Element {
        let args = json!({ "width": 900, "thickness": 100, "height": 2100 });
        element("D-1", "door.single", args, [0, 0, 0])
    }

    fn face(role: &str) -> FaceName {
        crate::stand_in::names(&wall("x").recipe)
            .unwrap()
            .into_iter()
            .find(|n| n.role == role)
            .unwrap()
    }

    /// A hosted element's record holds its host's face and its offsets, and reads back as written;
    /// writing it again replaces its face reference and keeps everything else it holds.
    #[test]
    fn a_hosted_record_reads_back_as_written() {
        let mut d = door();
        d.props.insert("note".to_owned(), "kept".to_owned());
        let along = Length::from_steps(80_000);
        write(
            &mut d,
            &i("W-1"),
            &face("exterior"),
            along,
            Length::from_mm(0),
        );
        assert_eq!(d.props[ALONG_KEY], "length:q0:80000");
        assert_eq!(d.props[UP_KEY], "length:q0:0");
        assert_eq!(d.references.len(), 1);
        assert_eq!(d.references[0].name, "box.exterior");
        assert_eq!(d.references[0].kind, "face");
        assert_eq!(d.references[0].want, Want::Carrier);
        assert_eq!(d.references[0].signature.as_deref(), Some("exterior"));
        let read_back = read(&d).unwrap().unwrap();
        assert_eq!(
            read_back,
            Hosting::OnFace {
                host: i("W-1"),
                face: "box.exterior".to_owned(),
                along,
                up: Length::from_mm(0),
            }
        );
        write(&mut d, &i("W-2"), &face("interior"), along, along);
        assert_eq!(d.references.len(), 1);
        assert_eq!(host_of(&d), Some(i("W-2")));
        assert_eq!(d.props["note"], "kept");
    }

    /// An older door, a face reference and no offsets, finds its host by that reference and sits by
    /// its position; anything else with no offsets is not hosted; a record half written does not read.
    #[test]
    fn an_older_door_is_hosted_by_its_reference_and_its_position() {
        let mut d = door();
        assert_eq!(read(&d).unwrap(), None);
        d.references.push(Reference {
            doc: None,
            element: i("W-1"),
            name: "box.exterior".to_owned(),
            kind: "face".to_owned(),
            want: Want::Carrier,
            signature: None,
        });
        assert_eq!(
            read(&d).unwrap(),
            Some(Hosting::ByPosition {
                host: i("W-1"),
                face: "box.exterior".to_owned(),
            })
        );
        let mut block = d.clone();
        block.recipe.op = "block".to_owned();
        assert_eq!(read(&block).unwrap(), None);
        let mut half = d.clone();
        half.props
            .insert(ALONG_KEY.to_owned(), "length:q0:0".to_owned());
        assert!(read(&half).unwrap_err().contains("half written"));
        half.props.insert(UP_KEY.to_owned(), "900".to_owned());
        assert!(read(&half).unwrap_err().contains("not a stored length"));
        half.references.clear();
        half.props
            .insert(UP_KEY.to_owned(), "length:q0:0".to_owned());
        assert!(read(&half).unwrap_err().contains("not 0"));
        assert_eq!(host_of(&half), None);
    }

    /// An offset puts a door along its wall from the wall's start and up from its base, flush with
    /// the side it is on: along x the exterior is at y = 0, along y at x = the wall's thickness.
    /// An older door's place is the difference of the two placements.
    #[test]
    fn an_offset_puts_a_door_flush_with_its_side() {
        let edition = Boxes.edition();
        let (along, up) = (Length::from_mm(1200), Length::from_mm(300));
        for (axis, role, expected) in [
            ("x", "exterior", [1200, 0, 300]),
            ("x", "interior", [1200, 100, 300]),
            ("y", "exterior", [100, 1200, 300]),
            ("y", "interior", [0, 1200, 300]),
        ] {
            let host = wall(axis);
            let mut d = door();
            write(&mut d, &host.id, &face(role), along, up);
            let hosting = read(&d).unwrap().unwrap();
            let got = at(&edition, &host, &host.recipe, &d, &d.recipe, &hosting).unwrap();
            assert_eq!([got.x, got.y, got.z], expected, "{axis} {role}");
            let placed = in_model(host.placement, got).unwrap();
            assert_eq!([placed.x - got.x, placed.y - got.y], [1000, 2000]);
        }
        let host = wall("x");
        let mut old = door();
        old.placement = Placement {
            x: 2500,
            y: 1950,
            z: 0,
        };
        let hosting = Hosting::ByPosition {
            host: host.id.clone(),
            face: "box.exterior".to_owned(),
        };
        let got = at(&edition, &host, &host.recipe, &old, &old.recipe, &hosting).unwrap();
        assert_eq!([got.x, got.y, got.z], [1500, -50, 0]);
    }

    fn q0(steps: i64) -> String {
        Value::Length(Length::from_steps(steps)).stored()
    }

    /// The default partition (12.5, 90, 12.5 mm), its line from `start` to `end` in whole
    /// millimetres, its exterior face `exterior` steps right of the line and its others `side`
    /// times 80,000, 656,000 and 736,000 steps less (a flipped wall's `side` is -1).
    fn layered(start: [i64; 2], end: [i64; 2], exterior: i64, side: i64) -> Element {
        let mm = |v: i64| q0(v * 6400);
        let face = [0, 80_000, 656_000, 736_000].map(|d| exterior - side * d);
        let layer = |f: &str, a: i64, b: i64| json!({ "function": f, "material": "m", "exterior": q0(a), "interior": q0(b) });
        let args = json!({
            "start": [mm(start[0]), mm(start[1])],
            "end": [mm(end[0]), mm(end[1])],
            "height": mm(2700),
            "layers": [
                layer("finish", face[0], face[1]),
                layer("structure", face[1], face[2]),
                layer("finish", face[2], face[3]),
            ],
        });
        element("W-1", "wall.layered", args, [1000, 2000, 0])
    }

    /// On a layered wall a door sits along its line from its start the way the wall runs, flush
    /// with its side to the nearest millimetre (57.5 mm rounds away from zero), up from its base,
    /// on all four axes and on a flipped wall (its exterior on the line's left).
    #[test]
    fn a_door_on_a_layered_wall_sits_flush_with_its_side() {
        let edition = Boxes.edition();
        let (along, up) = (Length::from_mm(1200), Length::from_mm(300));
        // The door is 900 wide and 100 thick.
        for (start, end, (exterior, side), role, expected) in [
            (
                [0, 0],
                [4000, 0],
                (368_000, 1),
                "exterior",
                [1200, -58, 300],
            ),
            (
                [0, 0],
                [4000, 0],
                (368_000, 1),
                "interior",
                [1200, -43, 300],
            ),
            (
                [4000, 0],
                [0, 0],
                (368_000, 1),
                "exterior",
                [1900, -43, 300],
            ),
            (
                [0, 0],
                [0, 4000],
                (368_000, 1),
                "exterior",
                [-43, 1200, 300],
            ),
            (
                [0, 0],
                [0, 4000],
                (368_000, 1),
                "interior",
                [-58, 1200, 300],
            ),
            (
                [0, 4000],
                [0, 0],
                (368_000, 1),
                "interior",
                [-43, 1900, 300],
            ),
            (
                [0, 0],
                [4000, 0],
                (-368_000, -1),
                "exterior",
                [1200, -43, 300],
            ),
            ([0, 0], [4000, 0], (0, 1), "exterior", [1200, 0, 300]),
        ] {
            let host = layered(start, end, exterior, side);
            let mut d = door();
            let face = crate::stand_in::names(&host.recipe)
                .unwrap()
                .into_iter()
                .find(|n| n.role == role)
                .unwrap();
            write(&mut d, &host.id, &face, along, up);
            let hosting = read(&d).unwrap().unwrap();
            let got = at(&edition, &host, &host.recipe, &d, &d.recipe, &hosting).unwrap();
            assert_eq!(
                [got.x, got.y, got.z],
                expected,
                "{start:?} {end:?} {exterior} {side} {role}"
            );
        }
        let mut d = door();
        let host = layered([0, 0], [4000, 0], 368_000, 1);
        write(
            &mut d,
            &host.id,
            &face("exterior"),
            Length::from_steps(80_000),
            up,
        );
        let hosting = read(&d).unwrap().unwrap();
        let fine = at(&edition, &host, &host.recipe, &d, &d.recipe, &hosting).unwrap_err();
        assert_eq!(fine.code, "NotWholeMillimetres");
        assert!(is_host(&host.recipe) && is_host(&wall("x").recipe));
        assert!(!is_host(&door().recipe));
    }

    /// On a wall at an angle a door is seated in the wall's frame (piece A83): on a 3:4:5 wall its
    /// origin, 1200 mm along and on the exterior face 57.5 mm right of the line, lands exactly at
    /// (766, 925.5) mm, so it is placed at the nearest millimetre, (766, 926), and its seat holds
    /// the rest; the recipe it is handed is its own with that seat, and nothing else.
    #[test]
    fn a_door_on_a_wall_at_an_angle_is_seated_in_its_frame() {
        let edition = Boxes.edition();
        let (along, up) = (Length::from_mm(1200), Length::from_mm(300));
        let angled = layered([0, 0], [3000, 4000], 368_000, 1);
        let mut d = door();
        write(&mut d, &angled.id, &face("exterior"), along, up);
        let hosting = read(&d).unwrap().unwrap();
        let (got, seated) =
            seat(&edition, &angled, &angled.recipe, &d, &d.recipe, &hosting).unwrap();
        assert_eq!([got.x, got.y, got.z], [766, 926, 300]);
        assert_eq!(
            seated.args[SEAT_ARG],
            json!({
                "way": [19_200_000, 25_600_000],
                "base": [-4_902_400, -5_926_400],
                "at": [7_680_000, -368_000],
            })
        );
        let (stored, held) = unseated(&seated).unwrap();
        assert_eq!(stored, d.recipe);
        assert_eq!(held.unwrap().plan([0, 0]), Some([0, -3200]));
    }

    /// The browser's package seats what it is handed as the server does ([`seating::seat_json`]):
    /// the same placement in the wall's frame and the same seated recipe, for a door and for a
    /// placed family, and a wall along an axis is no business of it.
    #[test]
    fn the_package_seats_as_the_server_does() {
        let edition = Boxes.edition();
        let (along, up) = (Length::from_mm(1200), Length::from_mm(300));
        let angled = layered([0, 0], [3000, 4000], 368_000, 1);
        let mut d = door();
        write(&mut d, &angled.id, &face("interior"), along, up);
        let hosting = read(&d).unwrap().unwrap();
        let (got, seated) =
            seat(&edition, &angled, &angled.recipe, &d, &d.recipe, &hosting).unwrap();
        let text = |recipe: &Recipe| serde_json::to_string(recipe).unwrap();
        let answer: serde_json::Value = serde_json::from_str(&seating::seat_json(
            &text(&angled.recipe),
            &text(&d.recipe),
            d.id.as_str(),
            "interior",
            &Value::Length(along).stored(),
            &Value::Length(up).stored(),
        ))
        .unwrap();
        assert_eq!(answer["seat"]["placement"], json!(got));
        assert_eq!(answer["seat"]["recipe"], json!(seated));
        let along_x = layered([0, 0], [4000, 0], 368_000, 1);
        let answer = seating::seat_json(
            &text(&along_x.recipe),
            &text(&d.recipe),
            "D-1",
            "exterior",
            &Value::Length(along).stored(),
            &Value::Length(up).stored(),
        );
        assert!(answer.contains("NotAtAnAngle"), "{answer}");
    }

    /// Each case where an offset puts nothing anywhere is a failure naming the door and why.
    #[test]
    fn an_offset_that_puts_nothing_says_why() {
        let edition = Boxes.edition();
        let host = wall("x");
        let mut d = door();
        write(
            &mut d,
            &host.id,
            &face("exterior"),
            Length::from_steps(80_000),
            Length::from_mm(0),
        );
        let hosting = read(&d).unwrap().unwrap();
        let code = |host: &Element, hosting: &Hosting| {
            at(&edition, host, &host.recipe, &d, &d.recipe, hosting).unwrap_err()
        };
        let fine = code(&host, &hosting);
        assert_eq!(fine.code, "NotWholeMillimetres");
        assert!(fine.message.starts_with("door D-1: "), "{}", fine.message);
        let mut whole = d.clone();
        write(
            &mut whole,
            &host.id,
            &face("top"),
            Length::from_mm(1),
            Length::from_mm(0),
        );
        let top = read(&whole).unwrap().unwrap();
        assert_eq!(
            at(&edition, &host, &host.recipe, &whole, &whole.recipe, &top)
                .unwrap_err()
                .code,
            "NotASide"
        );
        let mut block = host.clone();
        block.recipe.op = "block".to_owned();
        assert_eq!(code(&block, &hosting).code, "NotAHost");
        let other = Edition {
            engine: "elsewhere".to_owned(),
            ..edition.clone()
        };
        let named = at(
            &other,
            &host,
            &host.recipe,
            &whole,
            &whole.recipe,
            &read(&whole).unwrap().unwrap(),
        );
        assert_eq!(named.unwrap_err().code, "NotASide");
        let far = Placement {
            x: i64::MAX,
            y: 0,
            z: 0,
        };
        assert_eq!(in_model(far, far).unwrap_err().code, "TooBig");
    }
}
