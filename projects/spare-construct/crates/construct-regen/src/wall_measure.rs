//! What a layered wall reads back: its length, its face area, its volume and each layer's volume,
//! worked out each time from the wall as built and never stored (issue: a wall has no quantity to
//! read or to schedule). The same numbers are read-only parameters ([`read_only`]), for a page to
//! show and a schedule to list.
//!
//! The convention (decision note CON-A4-F2-P3-wall-quantities.md):
//! - **Length**: the wall's reference line, start to end, in grid steps. Exact for a wall along an
//!   axis; for a wall at any other angle the nearest whole grid step to the true length (an
//!   integer square root, within half a step), as a floor's perimeter is.
//! - **Area**: one face, less each opening's width times its height (the opening the wall's
//!   builder cuts, [`crate::inserts`]). Unjoined, the reference line's: length times height,
//!   exact for a wall along an axis. Joined, the other program's (its Area, read in its 2027, 12
//!   Dec 2026, piece A259): the larger of its two outer faces as built on its solids, so a wall
//!   running through a corner reads to the other wall's far face and one butting it to its near
//!   face (`built_face`); an angled corner makes one face longer, and the longer is read.
//! - **Volume**: per layer, the layer's plan area as built times the wall's height, less each
//!   opening's width times the layer's thickness times the opening's height; the wall's is the
//!   sum of its layers'. The layer's plan area is the sum of its solids' joined pieces' areas
//!   when the wall's joints are made ([`crate::wall_plan::Joints::solids`]: plain butts, as the
//!   other program measures them, piece A259), else its strip's, so a joint's trimming is
//!   counted. A layer with no thickness has none. An opening is cut through the whole
//!   thickness, so its box in a layer is its width along the wall by the layer's thickness; where
//!   that box does not lie wholly inside one of the layer's pieces (an opening that reaches into a
//!   joint), the cut is not a plain box and the quantities are refused ([`MeasureError`]) rather
//!   than guessed.
//!
//! Every sum is exact whole-number arithmetic through construct-params' `Length`, `Area` and
//! `Volume`: no float, and nothing rounded except a line's own length at an angle. Why this is
//! written here and not in a library: the numbers are the wall plan's own exact grid arithmetic
//! (the strip's area is the size of a cross product of grid vectors), and no library holds a
//! layered wall.
//!
//! A curved wall (piece A102, [`arc_quantities`]) reads the same three along its arc: its length
//! is its reference arc's (its radius times its sweep, the nearest step); its area that times its
//! height, less each opening's width (in its frame, square to the arc at its middle) times its
//! height; its volume the sum of the cells its builder makes of each layer round its openings
//! (`crate::arc::cells`), each cell's plan area times its height. Its facets are interim (the
//! interim register's row), so its layers' volumes are the facets' (a hair under the true
//! annulus's, by at most the chords' stray).
//!
//! A wall whose top or base is attached (job 28.4) reads its parts as its builder makes them
//! (construct-walls' `parts`, each piece of each layer from its own base to its own top): each
//! layer's volume is the sum of its parts' plan areas times their rises, exactly; its face is the
//! location line's length inside each part times that part's rise, the crossings exact fractions
//! (num-rational) and the sum rounded once to the nearest half square step. Where the line runs
//! along a side two parts share, the taller part's rise is counted. An opening whose height
//! passes the top or the base of a part it stands over is refused rather than guessed.
//!
//! Depends on [`crate::wall_plan`] (the wall as built), [`crate::inserts`] (the openings),
//! construct-walls' parts and construct-params. Nothing here is interim but the curved wall's
//! facets.

use crate::inserts::Insert;
use crate::joins;
use crate::parameters::{At, ParameterView};
use crate::wall_plan::{Attachments, Layered};
use construct_model::element::Element;
use construct_params::{Area, Definition, Holder, Kind, Length, Units, Value, Volume};
use kit_core::Id;
use kit_store::{Reader, StoreError};
use std::fmt;

/// The read-only parameter of a wall's length.
pub const LENGTH: &str = "wall.length";
/// The read-only parameter of a wall's face area.
pub const AREA: &str = "wall.area";
/// The read-only parameter of a wall's volume.
pub const VOLUME: &str = "wall.volume";
/// The read-only parameter that says whether a wall's top is attached (job 28.4).
pub const TOP_ATTACHED: &str = "wall.top-attached";
/// The read-only parameter that says whether a wall's base is attached.
pub const BASE_ATTACHED: &str = "wall.base-attached";

/// Why a wall's quantities are not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeasureError {
    /// A sum or a product does not fit.
    OutOfRange,
    /// An opening reaches into a joint: its box is not wholly inside one piece of the layer.
    OpeningInJoint {
        /// What the opening is called.
        who: String,
        /// The layer it reaches into, counting from 1 at the exterior.
        layer: usize,
    },
    /// An opening on a wall that does not run along an axis.
    OpeningNotAlongAxis(String),
    /// A layer is too thin to have an area on the grid at this angle.
    Degenerate,
    /// The wall's attachments do not part it (construct-walls' words).
    Attached(String),
    /// An opening passes the top or the base of the attached wall's part it stands in.
    OpeningPastAttached(String),
    /// Its type's regions do not stand in it (job 28.35), in the builder's words.
    Regions(String),
}

impl fmt::Display for MeasureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange => f.write_str("a quantity is beyond the kernel's grid"),
            Self::OpeningInJoint { who, layer } => write!(
                f,
                "{who} reaches into a joint of layer {layer}: its cut is not a plain box"
            ),
            Self::OpeningNotAlongAxis(who) => {
                write!(f, "{who} is in a wall that does not run along an axis")
            }
            Self::Degenerate => f.write_str("a layer is too thin to have an area at this angle"),
            Self::Attached(why) => write!(f, "its attachments do not part it: {why}"),
            Self::OpeningPastAttached(who) => write!(
                f,
                "{who} passes the top or the base where the wall is attached: its cut is not a plain box"
            ),
            Self::Regions(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for MeasureError {}

/// One layer's share of a wall.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerQuantity {
    /// What it does, in construct-walls' words.
    pub function: String,
    /// What it is made of, by material ID.
    pub material: String,
    /// How thick it is.
    pub thickness: Length,
    /// Its volume, openings taken out.
    pub volume: Volume,
}

/// What a wall reads back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quantities {
    /// Its reference line's length.
    pub length: Length,
    /// Its one-face area, openings taken out.
    pub area: Area,
    /// Its volume, openings taken out: its layers' sum.
    pub volume: Volume,
    /// Each layer's share, from the exterior.
    pub layers: Vec<LayerQuantity>,
}

/// The nearest whole number to the square root of `n` (never a tie, since `n` is whole).
/// Written here: `u128::isqrt` is the floor, and the rounding rule is the floor perimeter's.
fn nearest_root(n: u128) -> u128 {
    let root = n.isqrt();
    let edge = root.saturating_mul(root).saturating_add(root);
    if n > edge {
        root.saturating_add(1)
    } else {
        root
    }
}

fn length_of(wall: &Layered) -> Result<Length, MeasureError> {
    if let Some(steps) = wall.plan.axis_length() {
        return Ok(Length::from_steps(steps));
    }
    let [dx, dy] = wall.plan.direction();
    let square = |v: i64| u128::from(v.unsigned_abs()).saturating_mul(u128::from(v.unsigned_abs()));
    let root = nearest_root(square(dx).saturating_add(square(dy)));
    i64::try_from(root)
        .map(Length::from_steps)
        .map_err(|_| MeasureError::OutOfRange)
}

/// Twice the area of a counter-clockwise polygon, in square steps.
fn twice_area(corners: &[[i64; 2]]) -> Option<i128> {
    let mut sum = 0_i128;
    for (at, a) in corners.iter().enumerate() {
        let b = corners
            .get(at.checked_add(1)?)
            .or_else(|| corners.first())?;
        let part = i128::from(a[0])
            .checked_mul(i128::from(b[1]))?
            .checked_sub(i128::from(a[1]).checked_mul(i128::from(b[0]))?)?;
        sum = sum.checked_add(part)?;
    }
    Some(sum)
}

/// A piece's area, exactly: twice it in square steps is its half square steps (piece A103), so a
/// piece whose corners leave half a square step is held, not refused.
fn area_of(corners: &[[i64; 2]]) -> Result<Area, MeasureError> {
    twice_area(corners)
        .and_then(i128::checked_abs)
        .map(Area::from_half_square_steps)
        .ok_or(MeasureError::OutOfRange)
}

/// Whether `p` lies on or inside the convex counter-clockwise polygon `corners`.
fn inside(corners: &[[i64; 2]], p: [i64; 2]) -> bool {
    corners.iter().enumerate().all(|(at, a)| {
        let b = corners
            .get(at.saturating_add(1))
            .or_else(|| corners.first())
            .unwrap_or(a);
        let side = |v: i64, w: i64| i128::from(v).saturating_sub(i128::from(w));
        let cross = side(b[0], a[0])
            .saturating_mul(side(p[1], a[1]))
            .saturating_sub(side(b[1], a[1]).saturating_mul(side(p[0], a[0])));
        cross >= 0
    })
}

/// One opening's box in a layer: along the wall from `from` to `to`, across the layer between
/// `across`, as the four plan corners (the wall's axis index `axis`).
fn corners_of(axis: usize, [from, to]: [i64; 2], [c0, c1]: [i64; 2]) -> [[i64; 2]; 4] {
    let at = |along: i64, across: i64| {
        let mut p = [0_i64; 2];
        if let Some(slot) = p.get_mut(axis) {
            *slot = along;
        }
        if let Some(slot) = p.get_mut(1_usize.saturating_sub(axis)) {
            *slot = across;
        }
        p
    };
    [at(from, c0), at(to, c0), at(to, c1), at(from, c1)]
}

mod attached;

/// A layer's `pieces` times the wall's `height`, or where the wall is attached its pieces' parts,
/// each the solid of its corners' rounded heights as the builder makes it (construct-walls'
/// `Part::six_volume`, exact over each triangle of a sloped part), with those parts (none when it
/// is not attached). The sum is rounded once to the nearest half cubic step; a flat part's is
/// whole.
fn pieces_volume(
    wall: &Layered,
    pieces: &[Vec<[i64; 2]>],
    height: Length,
) -> Result<(Volume, Vec<construct_walls::Part>), MeasureError> {
    let mut volume = Volume::ZERO;
    let mut parted = Vec::new();
    let mut six: i128 = 0;
    for piece in pieces {
        let Some(attached) = &wall.attached else {
            volume = area_of(piece)?
                .checked_mul(height)
                .and_then(|share| volume.checked_add(share))
                .ok_or(MeasureError::OutOfRange)?;
            continue;
        };
        for part in parts_of(wall, attached, piece)? {
            six = part
                .six_volume()
                .and_then(|v| six.checked_add(v))
                .ok_or(MeasureError::OutOfRange)?;
            parted.push(part);
        }
    }
    let halves = halves_of_six(six).ok_or(MeasureError::OutOfRange)?;
    let volume = volume
        .checked_add(Volume::from_half_cubic_steps(halves))
        .ok_or(MeasureError::OutOfRange)?;
    Ok((volume, parted))
}

/// A volume given six times over in cubic steps, in half cubic steps (a third of it) to the
/// nearest; `None` beyond range.
fn halves_of_six(six: i128) -> Option<i128> {
    let (whole, left) = (six.checked_div_euclid(3)?, six.checked_rem_euclid(3)?);
    whole.checked_add(i128::from(left == 2))
}

/// The parts of `piece` (a layer's piece, in the wall's frame) as the builder parts it where the
/// wall is attached (construct-walls' `parts`).
pub(crate) fn parts_of(
    wall: &Layered,
    attached: &Attachments,
    piece: &[[i64; 2]],
) -> Result<Vec<construct_walls::Part>, MeasureError> {
    construct_walls::parts(piece, wall.height, &attached.tops, &attached.bases)
        .map_err(|e| MeasureError::Attached(e.to_string()))
}

/// Whether an opening from `from` to `to` along the wall's axis `axis`, from `foot` to `head`,
/// stands over a part whose base is above its foot or whose top is below its head anywhere (a
/// sloped part's highest base corner and lowest top corner): over any part it reaches along the
/// wall, so a part beside it at an angle counts too (refused, not guessed).
fn past_attached(
    parted: &[construct_walls::Part],
    axis: usize,
    [from, to]: [i64; 2],
    [foot, head]: [i64; 2],
) -> bool {
    parted.iter().any(|part| {
        let along = part.corners.iter().filter_map(|c| c.get(axis).copied());
        let (Some(low), Some(high)) = (along.clone().min(), along.max()) else {
            return false;
        };
        let (Some(base), Some(top)) = (
            part.bases().and_then(|b| b.into_iter().max()),
            part.tops().and_then(|t| t.into_iter().min()),
        ) else {
            return low < to && high > from;
        };
        low < to && high > from && (foot < base || head > top)
    })
}

fn product(a: Length, b: Length) -> Result<Area, MeasureError> {
    a.checked_mul(b).ok_or(MeasureError::OutOfRange)
}

/// One stretch of an outer face as built: an edge of a piece of the face's layer lying on the
/// face's line, and the piece.
struct Run<'a> {
    ends: [[i64; 2]; 2],
    piece: &'a [[i64; 2]],
}

/// The stretches of the face `offset` steps to the right of the wall's line among `pieces` (its
/// outer layer's solid pieces): each piece's edges with both ends within a step of the face's line.
fn runs<'a>(
    wall: &Layered,
    pieces: &'a [Vec<[i64; 2]>],
    offset: i64,
) -> Result<Vec<Run<'a>>, MeasureError> {
    let [start, end] = wall
        .plan
        .face(offset)
        .map_err(|_| MeasureError::OutOfRange)?;
    let wide = |v: i64| i128::from(v);
    let less = |p: [i64; 2], q: [i64; 2]| -> Option<[i128; 2]> {
        Some([
            wide(p[0]).checked_sub(wide(q[0]))?,
            wide(p[1]).checked_sub(wide(q[1]))?,
        ])
    };
    let d = less(end, start).ok_or(MeasureError::OutOfRange)?;
    let reach = d[0].unsigned_abs().max(d[1].unsigned_abs());
    // Within a step of the line: the corners are each rounded to the nearest step.
    let on = |p: [i64; 2]| -> Option<bool> {
        let r = less(p, start)?;
        let cross = d[0]
            .checked_mul(r[1])?
            .checked_sub(d[1].checked_mul(r[0])?)?;
        Some(cross.unsigned_abs() <= reach)
    };
    let mut out = Vec::new();
    for piece in pieces {
        for (at, &a) in piece.iter().enumerate() {
            let next = at.checked_add(1).and_then(|n| n.checked_rem(piece.len()));
            let Some(&b) = next.and_then(|n| piece.get(n)) else {
                continue;
            };
            let (Some(a_on), Some(b_on)) = (on(a), on(b)) else {
                return Err(MeasureError::OutOfRange);
            };
            if a != b && a_on && b_on {
                out.push(Run {
                    ends: [a, b],
                    piece,
                });
            }
        }
    }
    Ok(out)
}

/// How long the segment from `a` to `b` is: exact along an axis, else the nearest whole step.
fn segment_length([a, b]: [[i64; 2]; 2]) -> Result<Length, MeasureError> {
    let dx = u128::from(b[0].abs_diff(a[0]));
    let dy = u128::from(b[1].abs_diff(a[1]));
    let steps = if dx == 0 || dy == 0 {
        dx.max(dy)
    } else {
        nearest_root(dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy)))
    };
    i64::try_from(steps)
        .map(Length::from_steps)
        .map_err(|_| MeasureError::OutOfRange)
}

/// One opening's hole in a joined wall's faces: its own stretch along the wall's axis, in the
/// wall's frame and not cut back to the wall's ends, and its height.
type Hole = ([i64; 2], Length);

/// The holes the openings `inserts` make in a joined wall's faces ([`Hole`]), `origin` (the
/// wall's placement in grid steps) taken off; none for a wall at an angle, which hosts none.
fn holes(wall: &Layered, origin: [i64; 2], inserts: &[Insert]) -> Result<Vec<Hole>, MeasureError> {
    let Some(axis) = wall.plan.axis().map(crate::wall_plan::Axis::index) else {
        return Ok(Vec::new());
    };
    let base = origin.get(axis).copied().unwrap_or_default();
    inserts
        .iter()
        .map(|insert| {
            let along = |v: i64| v.checked_sub(base).ok_or(MeasureError::OutOfRange);
            let tall = insert
                .head
                .checked_sub(insert.foot)
                .ok_or(MeasureError::OutOfRange)?;
            Ok((
                [along(insert.reach[0])?, along(insert.reach[1])?],
                Length::from_steps(tall),
            ))
        })
        .collect()
}

/// What the holes `holes` take out of the stretch from `ends[0]` to `ends[1]` of a face along the
/// plan axis `axis`: each hole's overlap with it along the axis times the hole's height.
fn holes_in(axis: usize, ends: [[i64; 2]; 2], holes: &[Hole]) -> Result<Area, MeasureError> {
    let [a, b] = ends.map(|p| p.get(axis).copied().unwrap_or_default());
    let (low, high) = (a.min(b), a.max(b));
    let mut out = Area::ZERO;
    for &([from, to], tall) in holes {
        let overlap = high.min(to).saturating_sub(low.max(from));
        if overlap > 0 {
            let hole = product(Length::from_steps(overlap), tall)?;
            out = out.checked_add(hole).ok_or(MeasureError::OutOfRange)?;
        }
    }
    Ok(out)
}

/// A joined wall's face area as the other program reads it (its Area, read in its 2027, 12 Dec
/// 2026, piece A259): the larger of its two outer faces as built, each the face's stretches on its
/// solids' outer layers (a wall running through at a corner reads to the other's far face, one
/// stopping at another's face reads to that face, a T's through wall whole) times the wall's
/// height, or each stretch's rise along it where its top or base is attached, less the `holes` its
/// openings make in that face (an opening past a joined end takes out what it cuts of the layers
/// that run on past it).
fn built_face(
    wall: &Layered,
    solids: &crate::wall_plan::Joints,
    attached: Option<&Attachments>,
    height: Length,
    holes: &[Hole],
) -> Result<Area, MeasureError> {
    let axis = wall.plan.axis().map(crate::wall_plan::Axis::index);
    let thick: Vec<usize> = (0..wall.layers.len())
        .filter(|&at| wall.layers.get(at).is_some_and(|l| l.thickness() != 0))
        .collect();
    let (Some(&first), Some(&last)) = (thick.first(), thick.last()) else {
        return Err(MeasureError::Degenerate);
    };
    let sides = [
        (first, wall.layers.get(first).map(|l| l.exterior)),
        (last, wall.layers.get(last).map(|l| l.interior)),
    ];
    let mut larger: Option<Area> = None;
    for (at, offset) in sides {
        let (Some(pieces), Some(offset)) = (solids.layers.get(at), offset) else {
            return Err(MeasureError::Degenerate);
        };
        let mut side = Area::ZERO;
        for run in runs(wall, pieces, offset)? {
            let length = segment_length(run.ends)?;
            let stretch = match attached {
                Some(attached) => attached::along(wall, attached, run.piece, run.ends, length)?,
                None => product(length, height)?,
            };
            let taken = match axis {
                Some(axis) => holes_in(axis, run.ends, holes)?,
                None => Area::ZERO,
            };
            let stretch = stretch.checked_sub(taken).ok_or(MeasureError::OutOfRange)?;
            side = side.checked_add(stretch).ok_or(MeasureError::OutOfRange)?;
        }
        larger = Some(larger.map_or(side, |most| most.max(side)));
    }
    larger.ok_or(MeasureError::Degenerate)
}

/// The wall's length and its one-face area, openings taken out: its length is its drawn line's,
/// its face its larger outer face as built where it is joined (`built_face`), each opening's
/// hole in it as built. `origin` is the wall's placement in grid steps, which the openings'
/// places (in the model's plan) are taken from.
///
/// # Errors
/// [`MeasureError::OutOfRange`], or [`MeasureError::OpeningNotAlongAxis`] for an opening in a wall
/// that does not run along an axis.
pub fn face(
    wall: &Layered,
    origin: [i64; 2],
    inserts: &[Insert],
) -> Result<(Length, Area), MeasureError> {
    let length = length_of(wall)?;
    let height = Length::from_steps(wall.height);
    if let (None, Some(first)) = (wall.plan.axis(), inserts.first()) {
        return Err(MeasureError::OpeningNotAlongAxis(first.who.clone()));
    }
    if let Some(joints) = &wall.joined {
        let holes = holes(wall, origin, inserts)?;
        let area = built_face(
            wall,
            joints.solids(),
            wall.attached.as_ref(),
            height,
            &holes,
        )?;
        return Ok((length, area));
    }
    let mut area = match &wall.attached {
        Some(attached) => attached::face(wall, attached, length)?,
        None => product(length, height)?,
    };
    for insert in inserts {
        let width = Length::from_steps(
            insert
                .high
                .checked_sub(insert.low)
                .ok_or(MeasureError::OutOfRange)?,
        );
        let tall = Length::from_steps(
            insert
                .head
                .checked_sub(insert.foot)
                .ok_or(MeasureError::OutOfRange)?,
        );
        area = area
            .checked_sub(product(width, tall)?)
            .ok_or(MeasureError::OutOfRange)?;
    }
    Ok((length, area))
}

/// What the wall `wall` (in its element's frame) reads back, with the openings `inserts` hosted
/// in it (in the model's plan, so `origin`, the wall's placement in grid steps, is taken off).
///
/// # Errors
/// [`MeasureError`], as its variants say.
pub fn quantities(
    wall: &Layered,
    origin: [i64; 2],
    inserts: &[Insert],
) -> Result<Quantities, MeasureError> {
    let (length, area) = face(wall, origin, inserts)?;
    // Each layer's volume, or, where its type's layers change up its height (job 28.35), each
    // region's, counted to the layer that owns it.
    let columns =
        crate::wall_regions::columns(wall).map_err(|e| MeasureError::Regions(e.message))?;
    let mut shares = vec![Volume::ZERO; wall.layers.len()];
    for column in &columns {
        if column.strip.thickness() == 0 {
            continue;
        }
        let share = column_share(wall, origin, inserts, column)?;
        let slot = shares.get_mut(column.at).ok_or(MeasureError::OutOfRange)?;
        *slot = slot.checked_add(share).ok_or(MeasureError::OutOfRange)?;
    }
    let mut layers = Vec::with_capacity(wall.layers.len());
    let mut volume = Volume::ZERO;
    for (layer, share) in wall.layers.iter().zip(shares) {
        let thickness = Length::from_steps(
            i64::try_from(layer.thickness()).map_err(|_| MeasureError::OutOfRange)?,
        );
        volume = volume.checked_add(share).ok_or(MeasureError::OutOfRange)?;
        layers.push(LayerQuantity {
            function: layer.function.clone(),
            material: layer.material.clone(),
            thickness,
            volume: share,
        });
    }
    Ok(Quantities {
        length,
        area,
        volume,
        layers,
    })
}

/// The volume of one solid of `wall` (a layer, or a region of a type whose layers change up its
/// height, job 28.35), less each opening's box where it reaches into it: a region's from its own
/// bottom to its own top, an opening's cut the part of its height within them.
///
/// # Errors
/// [`MeasureError`], as its variants say.
fn column_share(
    wall: &Layered,
    origin: [i64; 2],
    inserts: &[Insert],
    column: &crate::wall_regions::Column<'_>,
) -> Result<Volume, MeasureError> {
    let (at, layer) = (column.at, column.strip);
    let [low, high] = column.up.unwrap_or([0, wall.height]);
    let height = Length::from_steps(high.checked_sub(low).ok_or(MeasureError::OutOfRange)?);
    // Its solids' pieces (piece A259): the other program's quantities are its solids', plain
    // butts at a joint.
    let pieces: Vec<Vec<[i64; 2]>> = if let Some((joints, k)) = column.band {
        // A band's layer (piece A261): the band's solids' pieces.
        joints.solids().layers.get(k).cloned().unwrap_or_default()
    } else if let Some(joined) = &wall.joined {
        joined.solids().layers.get(at).cloned().unwrap_or_default()
    } else {
        let (corners, _) = wall
            .plan
            .strip(layer.exterior, layer.interior)
            .map_err(|_| MeasureError::Degenerate)?;
        vec![corners.to_vec()]
    };
    let (mut share, parted) = pieces_volume(wall, &pieces, height)?;
    let Some(axis) = wall.plan.axis().map(crate::wall_plan::Axis::index) else {
        return Ok(share);
    };
    let across_index = 1_usize.saturating_sub(axis);
    let line = wall
        .plan
        .start()
        .get(across_index)
        .copied()
        .unwrap_or_default();
    let face = |offset: i64| {
        wall.plan
            .across(offset)
            .ok()
            .and_then(|r| r.get(across_index).copied())
            .and_then(|r| r.checked_add(line))
    };
    let (Some(c0), Some(c1)) = (face(layer.exterior), face(layer.interior)) else {
        return Err(MeasureError::OutOfRange);
    };
    let band = [c0.min(c1), c0.max(c1)];
    for insert in inserts {
        // The part of its height within the solid: all of it in a layer, as it always was.
        let tall = match column.up {
            None => insert.head.checked_sub(insert.foot),
            Some(_) => insert.head.min(high).checked_sub(insert.foot.max(low)),
        }
        .ok_or(MeasureError::OutOfRange)?;
        if column.up.is_some() && tall <= 0 {
            continue;
        }
        let along = |v: i64| v.checked_sub(origin.get(axis).copied().unwrap_or(0));
        let (Some(from), Some(to)) = (along(insert.low), along(insert.high)) else {
            return Err(MeasureError::OutOfRange);
        };
        let rect = corners_of(axis, [from, to], band);
        if past_attached(&parted, axis, [from, to], [insert.foot, insert.head]) {
            return Err(MeasureError::OpeningPastAttached(insert.who.clone()));
        }
        if !pieces
            .iter()
            .any(|piece| rect.iter().all(|p| inside(piece, *p)))
        {
            return Err(MeasureError::OpeningInJoint {
                who: insert.who.clone(),
                layer: at.saturating_add(1),
            });
        }
        let across = Length::from_steps(
            band[1]
                .checked_sub(band[0])
                .ok_or(MeasureError::OutOfRange)?,
        );
        let width = Length::from_steps(to.checked_sub(from).ok_or(MeasureError::OutOfRange)?);
        let cut = product(width, across)?
            .checked_mul(Length::from_steps(tall))
            .ok_or(MeasureError::OutOfRange)?;
        share = share.checked_sub(cut).ok_or(MeasureError::OutOfRange)?;
    }
    Ok(share)
}

/// What the curved wall `wall` reads back, its layers cut round its openings as `cells` gives them
/// (the module header): its arc's length, its one-face area less each opening's width times its
/// height, and each layer's volume the sum of its cells', exactly: twice it in cubic steps is its
/// half cubic steps (piece A103).
///
/// # Errors
/// [`MeasureError::OutOfRange`] when a sum or a product does not fit.
pub fn arc_quantities(
    wall: &crate::arc::ArcWall,
    cells: &crate::kernel::ArcCells,
) -> Result<Quantities, MeasureError> {
    let length = Length::from_steps(wall.arc.length().map_err(|_| MeasureError::OutOfRange)?);
    let height = Length::from_steps(wall.height);
    let mut area = product(length, height)?;
    for &[width, foot, head] in &cells.openings {
        let tall = Length::from_steps(head.checked_sub(foot).ok_or(MeasureError::OutOfRange)?);
        area = area
            .checked_sub(product(Length::from_steps(width), tall)?)
            .ok_or(MeasureError::OutOfRange)?;
    }
    let mut layers = Vec::with_capacity(wall.layers.len());
    let mut volume = Volume::ZERO;
    for (at, layer) in wall.layers.iter().enumerate() {
        let mut twice = 0_i128;
        for cell in cells.layers.get(at).map(Vec::as_slice).unwrap_or_default() {
            let tall = i128::from(
                cell.head
                    .checked_sub(cell.foot)
                    .ok_or(MeasureError::OutOfRange)?,
            );
            let part = twice_area(&cell.corners)
                .ok_or(MeasureError::OutOfRange)?
                .abs()
                .checked_mul(tall)
                .ok_or(MeasureError::OutOfRange)?;
            twice = twice.checked_add(part).ok_or(MeasureError::OutOfRange)?;
        }
        let share = Volume::from_half_cubic_steps(twice);
        volume = volume.checked_add(share).ok_or(MeasureError::OutOfRange)?;
        layers.push(LayerQuantity {
            function: layer.function.clone(),
            material: layer.material.clone(),
            thickness: Length::from_steps(
                i64::try_from(layer.thickness()).map_err(|_| MeasureError::OutOfRange)?,
            ),
            volume: share,
        });
    }
    Ok(Quantities {
        length,
        area,
        volume,
        layers,
    })
}

fn define(id: &str, name: &str, kind: Kind) -> Option<Definition> {
    let id = Id::parse(id).ok()?;
    Definition::new(id, name, kind, Holder::Instance).ok()
}

/// A wall's read-only parameters, each with its value: length, area and volume, then each layer's
/// volume (`wall.layer-<k>.volume`, from 1 at the exterior, named with the layer's function and
/// material), in that order.
#[must_use]
pub fn read_only(q: &Quantities) -> Vec<(Definition, Option<Value>)> {
    let mut rows = Vec::with_capacity(q.layers.len().saturating_add(3));
    let fixed_rows = [
        (LENGTH, "Length", Kind::Length, Value::Length(q.length)),
        (AREA, "Area", Kind::Area, Value::Area(q.area)),
        (VOLUME, "Volume", Kind::Volume, Value::Volume(q.volume)),
    ];
    for (id, name, kind, value) in fixed_rows {
        if let Some(def) = define(id, name, kind) {
            rows.push((def, Some(value)));
        }
    }
    for (at, layer) in q.layers.iter().enumerate() {
        let k = at.saturating_add(1);
        let name = format!("Layer {k} ({}, {}) volume", layer.function, layer.material);
        if let Some(def) = define(&format!("wall.layer-{k}.volume"), &name, Kind::Volume) {
            rows.push((def, Some(Value::Volume(layer.volume))));
        }
    }
    rows
}

/// Whether a layered wall's top and its base are attached, as its record keeps them
/// (construct-walls' `Attached`): the other program's Top is Attached and Base is Attached, read
/// only, Yes or No. A record whose attachments do not read shows neither.
#[must_use]
pub fn attached_rows(wall: &Element) -> Vec<(Definition, Option<Value>)> {
    let Ok(attached) =
        construct_walls::Attached::of(wall.recipe.args.get(construct_walls::ATTACHED))
    else {
        return Vec::new();
    };
    [
        (TOP_ATTACHED, "Top is Attached", construct_walls::End::Top),
        (
            BASE_ATTACHED,
            "Base is Attached",
            construct_walls::End::Base,
        ),
    ]
    .into_iter()
    .filter_map(|(id, name, end)| {
        define(id, name, Kind::YesNo)
            .map(|def| (def, Some(Value::YesNo(!attached.at(end).is_empty()))))
    })
    .collect()
}

/// A wall's read-only parameters as a page shows them, worked out of the document as it stands
/// now: its recipe as built (its type's layers and its joints filled), the openings hosted in it
/// ([`crate::inserts`]) and [`quantities`], each row marked `read-only`. A record that is not a
/// layered wall, or one that does not build, has none (its built row says why). When the
/// quantities are refused ([`MeasureError`], an opening reaching into a joint) the length and the
/// face area are still given, and the volume row has no value and says why.
///
/// # Errors
/// A [`StoreError`] when the store fails.
pub async fn read_only_view<R: Reader>(
    reader: &mut R,
    project: &Id,
    document: &Id,
    wall: &Element,
    units: &Units,
) -> Result<Vec<ParameterView>, StoreError> {
    let shown = |rows: Vec<(Definition, Option<Value>)>| -> Vec<ParameterView> {
        rows.into_iter()
            .map(|(def, value)| crate::slabs::shown(&def, value, units))
            .collect()
    };
    if crate::arc::is_arc(&wall.recipe) {
        let Ok(recipe) = joins::recipe_at(reader, project, document, wall, At::Now).await? else {
            return Ok(Vec::new());
        };
        let (Ok(arc), Some(cells)) = (
            crate::arc::ArcWall::of(&recipe),
            crate::inserts::arc_cells_of(reader, project, document, wall).await?,
        ) else {
            return Ok(Vec::new());
        };
        return Ok(match arc_quantities(&arc, &cells) {
            Ok(q) => shown(read_only(&q)),
            Err(_) => Vec::new(),
        });
    }
    if !crate::wall_plan::is_layered(&wall.recipe) {
        return Ok(Vec::new());
    }
    let attached = shown(attached_rows(wall));
    let Ok(recipe) = joins::recipe_at(reader, project, document, wall, At::Now).await? else {
        return Ok(attached);
    };
    let Ok(layered) = Layered::of(&recipe) else {
        return Ok(attached);
    };
    let inserts = crate::inserts::of_wall(reader, project, document, wall).await?;
    let (Some(x), Some(y)) = (
        Length::checked_from_mm(wall.placement.x),
        Length::checked_from_mm(wall.placement.y),
    ) else {
        return Ok(attached);
    };
    let mut rows = attached;
    rows.extend(
        match quantities(&layered, [x.steps(), y.steps()], &inserts) {
            Ok(q) => shown(read_only(&q)),
            Err(why) => {
                // The face does not depend on the joints: give it, and say why the volume is not.
                let mut rows = Vec::new();
                if let Ok((length, area)) = face(&layered, [x.steps(), y.steps()], &inserts) {
                    for (id, name, kind, value) in [
                        (LENGTH, "Length", Kind::Length, Value::Length(length)),
                        (AREA, "Area", Kind::Area, Value::Area(area)),
                    ] {
                        if let Some(def) = define(id, name, kind) {
                            rows.push(crate::slabs::shown(&def, Some(value), units));
                        }
                    }
                }
                if let Some(def) = define(VOLUME, "Volume", Kind::Volume) {
                    let mut row = crate::slabs::shown(&def, None, units);
                    row.reason = Some(why.to_string());
                    rows.push(row);
                }
                rows
            }
        },
    );
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::halves_of_six;

    #[test]
    fn six_volumes_become_half_cubic_steps_to_the_nearest() {
        assert_eq!(halves_of_six(0), Some(0));
        assert_eq!(halves_of_six(3), Some(1));
        assert_eq!(halves_of_six(4), Some(1));
        assert_eq!(halves_of_six(5), Some(2));
        assert_eq!(halves_of_six(6), Some(2));
        assert_eq!(halves_of_six(i128::MAX), Some(i128::MAX / 3));
    }
}
