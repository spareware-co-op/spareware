//! Slab edges tied to walls (piece A173, plan jobs 28.12 and 28.6; construct-standard 04, read from
//! the other program's 2027 on 12 Dec 2026): a ceiling placed by a click in a room has each edge of
//! its outline tied to the wall it runs along, and a floor's or a ceiling's line picked from a wall
//! is tied to it (construct-slabs' `ties`); whenever a command changes one of those walls the floor
//! or ceiling follows it in the same entry.
//!
//! - [`tied_outline`]: the ties of an outline found by the room search (`ceiling.create` and
//!   `ceiling.boundary` with `at`): each edge on the finish face toward the room of the wall the
//!   search found it on, the face being whichever of the wall's two finish faces the edge lies on,
//!   offset 0 (the Automatic Ceiling's lines carry "Wall offset" 0).
//! - [`follow`]: after every command but an undo or a redo ([`crate::cloud::ProjectCommands`]), each
//!   wall the entry changed has every ceiling tied to it found again: each tied edge on its wall's
//!   face as the wall now stands (construct-regen's `Layered::tied_face`), the corners where the
//!   lines meet (construct-slabs' `reshaped`). A wall the entry deleted unties its edges where they
//!   are (the line stays, untied, as in the other program). A ceiling whose new outline cannot be
//!   made (its loop would cross itself) turns the whole command back, in words naming it. An undo
//!   or a redo puts every record back as it was, the ceilings with their walls, and is not followed.
//! - [`still_on`]: the ties of a new outline that still lie on their walls' faces; an edge moved off
//!   its face by hand (`ceiling.boundary`) is untied.

use crate::cloud::curtains::listed_of_kind;
use crate::cloud::elements::write_record;
use crate::cloud::undo::record_of;
use construct_model::element::Element;
use construct_regen::parameters::{At, read_context_at, read_type_at, recipe_at, type_of};
use construct_regen::wall_plan::Layered;
use construct_slabs::{
    Boundary, CEILING_KIND, FLOOR_KIND, Point, Ring, Shape, SlabError, Ties, WallTie,
    ceiling_shape_of, reshaped, shape_of, ties_of, with_boundary, with_ceiling_boundary,
    with_ceiling_ties, with_floor_ties,
};
use construct_walls::{Side, assembly_of};
use kit_core::Id;
use kit_ops::Change;
use kit_store::{Place, StoreError, Txn, to_row};
use std::collections::{BTreeMap, BTreeSet};

/// The line, in the model's grid steps, that an edge tied by `tie` runs along as its wall now
/// stands; `None` when the wall is gone, is not a layered wall, or its face cannot be read.
///
/// # Errors
/// A store error.
pub(crate) async fn tied_line<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    tie: &WallTie,
) -> Result<Option<(Point, Point)>, StoreError> {
    let Some((_, wall)) =
        construct_regen::parameters::read_element(txn, project, document, &tie.wall).await?
    else {
        return Ok(None);
    };
    let Some(core) = core_of(txn, project, document, &wall).await? else {
        return Ok(None);
    };
    // Its recipe as the builders take it: its parameters and type filled, and its height from its
    // ties (a wall up to a level has its top tie filled from where its levels place it).
    let Ok(placed) =
        construct_regen::levels::placed(txn, project, document, &wall, At::Now).await?
    else {
        return Ok(None);
    };
    let Ok(recipe) = recipe_at(txn, project, document, &wall, At::Now).await? else {
        return Ok(None);
    };
    let Ok(layered) =
        construct_regen::levels::filled(&recipe, &placed).and_then(|filled| Layered::of(&filled))
    else {
        return Ok(None);
    };
    let Ok([from, to]) = layered.tied_face(core, tie.exterior, tie.core, tie.offset.steps()) else {
        return Ok(None);
    };
    let placed = |[x, y]: [i64; 2]| -> Option<Point> {
        Some(Point {
            x: x.checked_add(wall.placement.x)?,
            y: y.checked_add(wall.placement.y)?,
        })
    };
    Ok(placed(from).zip(placed(to)))
}

/// A wall's type's two core boundaries, `[exterior, interior]` as layer indices; `None` when its
/// type does not read as a wall type.
async fn core_of<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    wall: &Element,
) -> Result<Option<[usize; 2]>, StoreError> {
    let Some(type_id) = type_of(wall) else {
        return Ok(None);
    };
    let Ok(context) = read_context_at(txn, project, document, At::Now).await? else {
        return Ok(None);
    };
    let Ok(ty) = read_type_at(txn, project, document, &type_id, &context, At::Now).await? else {
        return Ok(None);
    };
    Ok(assembly_of(&ty).ok().map(|assembly| {
        [
            assembly.boundary(Side::Exterior),
            assembly.boundary(Side::Interior),
        ]
    }))
}

/// How far `p` is from the line through `line`, times the line's length (a cross product), in
/// square grid steps; `None` beyond what it holds.
fn off_line(line: (Point, Point), point: Point) -> Option<i128> {
    let (start, end) = line;
    let along = (
        i128::from(end.x).checked_sub(i128::from(start.x))?,
        i128::from(end.y).checked_sub(i128::from(start.y))?,
    );
    let gap = (
        i128::from(point.x).checked_sub(i128::from(start.x))?,
        i128::from(point.y).checked_sub(i128::from(start.y))?,
    );
    along
        .0
        .checked_mul(gap.1)?
        .checked_sub(along.1.checked_mul(gap.0)?)
        .map(i128::abs)
}

/// The length of the line through `line`, squared, in square grid steps.
fn length_squared(line: (Point, Point)) -> Option<i128> {
    let dx = i128::from(line.1.x).checked_sub(i128::from(line.0.x))?;
    let dy = i128::from(line.1.y).checked_sub(i128::from(line.0.y))?;
    dx.checked_mul(dx)?.checked_add(dy.checked_mul(dy)?)
}

/// Whether the edge from `from` to `to` lies on `line`, both its ends within a grid step of it (a
/// corner the room search or a crossing rounded once).
fn lies_on(line: (Point, Point), from: Point, to: Point) -> bool {
    let Some(length) = length_squared(line).filter(|l| *l > 0) else {
        return false;
    };
    // |cross| / length <= 1 step, squared: cross^2 <= length^2 steps^2.
    [from, to].iter().all(|p| {
        off_line(line, *p)
            .and_then(|cross| cross.checked_mul(cross))
            .is_some_and(|c| c <= length)
    })
}

/// The ties of an outline the room search found (`walls`: each edge's ID and the wall it runs
/// along, in the boundary's own order), as the module header says. An edge whose wall's finish
/// faces it lies on neither of is left untied.
///
/// # Errors
/// A store error.
pub(crate) async fn tied_outline<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    boundary: &Boundary,
    walls: &BTreeMap<Id, Id>,
) -> Result<Ties, StoreError> {
    let mut ties = Ties::new();
    let rings = std::iter::once(Ring::Outer).chain((0..boundary.holes().len()).map(Ring::Hole));
    for ring in rings {
        let Some(corners) = boundary.corners(ring) else {
            continue;
        };
        for (k, (edge, from)) in corners.iter().enumerate() {
            let Some(wall) = walls.get(edge) else {
                continue;
            };
            let Some((_, to)) = corners.get(k.saturating_add(1)).or_else(|| corners.first()) else {
                continue;
            };
            for exterior in [false, true] {
                let tie = WallTie {
                    wall: wall.clone(),
                    exterior,
                    core: false,
                    offset: construct_params::Length::from_steps(0),
                };
                if let Some(line) = tied_line(txn, project, document, &tie).await?
                    && lies_on(line, *from, *to)
                {
                    ties.insert(edge.clone(), tie);
                    break;
                }
            }
        }
    }
    Ok(ties)
}

/// The ties of `ties` whose edges, in `boundary`, still lie on their walls' faces as they stand;
/// an edge moved off its face (or a wall gone) is untied.
///
/// # Errors
/// A store error.
pub(crate) async fn still_on<T: Txn>(
    txn: &mut T,
    project: &Id,
    document: &Id,
    boundary: &Boundary,
    ties: &Ties,
) -> Result<Ties, StoreError> {
    let mut kept = Ties::new();
    let rings = std::iter::once(Ring::Outer).chain((0..boundary.holes().len()).map(Ring::Hole));
    for ring in rings {
        let Some(corners) = boundary.corners(ring) else {
            continue;
        };
        for (k, (edge, from)) in corners.iter().enumerate() {
            let Some(tie) = ties.get(edge) else {
                continue;
            };
            let Some((_, to)) = corners.get(k.saturating_add(1)).or_else(|| corners.first()) else {
                continue;
            };
            if let Some(line) = tied_line(txn, project, document, tie).await?
                && lies_on(line, *from, *to)
            {
                kept.insert(edge.clone(), tie.clone());
            }
        }
    }
    Ok(kept)
}

/// A floor's or a ceiling's whole shape, as its recipe holds it.
fn slab_shape(record: &Element) -> Result<Shape, SlabError> {
    if record.kind == CEILING_KIND {
        ceiling_shape_of(&record.recipe)
    } else {
        shape_of(&record.recipe)
    }
}

/// A floor's or a ceiling's record with `outline` in place of its own and its ties `ties`.
fn with_slab_outline(
    record: Element,
    outline: &Boundary,
    ties: &Ties,
) -> Result<Element, SlabError> {
    if record.kind == CEILING_KIND {
        with_ceiling_boundary(record, outline).and_then(|record| with_ceiling_ties(record, ties))
    } else {
        with_boundary(record, outline).and_then(|record| with_floor_ties(record, ties))
    }
}

/// Follows the walls entry's `changes` changed, as the module header says: writes each ceiling it
/// reshapes or unties again, adding its change to `changes`. The inner error turns the command
/// back.
///
/// # Errors
/// A store error, or a record a change names missing.
pub(crate) async fn follow<T: Txn>(
    txn: &mut T,
    project: &Id,
    changes: &mut Vec<Change>,
) -> Result<Result<(), String>, StoreError> {
    // The walls the entry changed, by document, and which of them it deleted.
    let mut walls: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
    let mut gone: BTreeSet<Id> = BTreeSet::new();
    let mut touched: BTreeSet<Id> = BTreeSet::new();
    for change in changes.iter() {
        touched.insert(change.piece.clone());
        let before = record_of(txn, project, change.before.as_ref()).await?;
        let after = record_of(txn, project, change.after.as_ref()).await?;
        let Some(record) = after.as_ref().or(before.as_ref()) else {
            continue;
        };
        if record.kind != "wall" {
            continue;
        }
        walls
            .entry(record.document.clone())
            .or_default()
            .insert(record.id.clone());
        if after.is_none() {
            gone.insert(record.id.clone());
        }
    }
    for (document, changed) in walls {
        // The floors and ceilings tied to a changed wall, found by kind (not by reading every
        // record: a wall drawn reads only those), each as it is now.
        let tied_here = |record: &Element| {
            (record.kind == CEILING_KIND || record.kind == FLOOR_KIND)
                && ties_of(&record.recipe.args)
                    .is_ok_and(|ties| ties.values().any(|tie| changed.contains(&tie.wall)))
        };
        // By ID: a floor or a ceiling an entry after the cursor wrote is in both lists.
        let mut slabs = BTreeMap::new();
        for kind in [CEILING_KIND, FLOOR_KIND] {
            for slab in listed_of_kind(txn, project, &document, kind, tied_here).await? {
                slabs.insert(slab.id.clone(), slab);
            }
        }
        for ceiling in slabs.into_values() {
            // A ceiling the command wrote itself is as the command left it.
            if touched.contains(&ceiling.id) {
                continue;
            }
            let Ok(ties) = ties_of(&ceiling.recipe.args) else {
                continue;
            };
            let Ok(shape) = slab_shape(&ceiling) else {
                continue;
            };
            let mut lines = BTreeMap::new();
            let mut kept = Ties::new();
            for (edge, tie) in &ties {
                if gone.contains(&tie.wall) {
                    continue;
                }
                kept.insert(edge.clone(), tie.clone());
                if let Some(line) = tied_line(txn, project, &document, tie).await? {
                    lines.insert(edge.clone(), line);
                }
            }
            let name = ceiling.name.clone();
            let outline = match reshaped(shape.boundary(), &lines) {
                Ok(outline) => outline,
                Err(e) => return Ok(Err(format!("{name} follows its walls: {e}"))),
            };
            let record = match with_slab_outline(ceiling.clone(), &outline, &kept) {
                Ok(record) => record,
                Err(e) => return Ok(Err(format!("{name} follows its walls: {e}"))),
            };
            if record == ceiling {
                continue;
            }
            let before =
                construct_regen::parameters::read_element(txn, project, &document, &ceiling.id)
                    .await?
                    .map(|(hash, _)| hash);
            let hash = write_record(txn, project, &record).await?;
            let pointer = Place::Piece {
                project: project.clone(),
                document: document.clone(),
                piece: record.id.clone(),
            };
            txn.put(pointer.key(), to_row(&hash.as_str())?).await?;
            changes.push(Change {
                piece: record.id.clone(),
                before,
                after: Some(hash),
            });
        }
    }
    Ok(Ok(()))
}
