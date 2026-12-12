//! What a ceiling reads back, worked out each time from its boundary, its type and its grid and
//! never stored: the quantities of a floor of the same layers ([`crate::quantities`]) under a
//! ceiling's own parameter IDs, and its tiles.
//!
//! The read-only parameters ([`ceiling_read_only`]): [`AREA`], [`PERIMETER`], [`THICKNESS`],
//! [`VOLUME`] and [`MASS`] (kilograms, three places), and, for a ceiling with a grid whose tiles
//! can be counted ([`crate::Grid::tiles`]), [`TILES`] (every tile with any part in the ceiling)
//! and [`TILES_CUT`] (those the outline cuts). A ceiling's area is the one a schedule lists.

use crate::error::SlabError;
use crate::layers::Layers;
use crate::measure::Quantities;
use crate::shape::Shape;
use crate::square::Depths;
use crate::tiles::Tiles;
use construct_params::{Decimal, Definition, Holder, Kind, Length, Value};
use kit_core::Id;

/// The read-only parameter of a ceiling's area.
pub const AREA: &str = "ceiling.area";
/// The read-only parameter of a ceiling's perimeter, its openings' edges included.
pub const PERIMETER: &str = "ceiling.perimeter";
/// The read-only parameter of a ceiling's total thickness, its type's.
pub const THICKNESS: &str = "ceiling.thickness";
/// The read-only parameter of a ceiling's volume.
pub const VOLUME: &str = "ceiling.volume";
/// The read-only parameter of a ceiling's mass, in kilograms.
pub const MASS: &str = "ceiling.mass";
/// The read-only parameter of the number of tiles of a ceiling's grid that lie in it.
pub const TILES: &str = "ceiling.tiles";
/// The read-only parameter of the number of those tiles that are cut.
pub const TILES_CUT: &str = "ceiling.tiles-cut";
/// The read-only parameter of the highest point of a shape-edited (piece A121) or sloped (piece
/// A172) ceiling's exposed face, from where its tie puts it.
pub const HIGHEST: &str = "ceiling.highest";
/// The read-only parameter of the lowest point of a shape-edited or sloped ceiling's exposed face,
/// from where its tie puts it.
pub const LOWEST: &str = "ceiling.lowest";

/// The lowest and highest points of the exposed face of a ceiling of `layers` with this `shape`,
/// from where its tie puts it: the top face's height at each corner of each triangle less the
/// depth of the last layer face under that corner (measured square to the top, piece A113) and
/// plus the type's total thickness, which the plain exposed face lies under the top face by. For
/// a ceiling sloped by an arrow (piece A172), the slope's own heights at the corners of its outer
/// loop: the builders lift its top by its layers' depth square to the slope, so its exposed face is
/// the sloped plane through those heights. `None` for a ceiling whose top is neither shape-edited
/// nor sloped, whose exposed face is flat at its tie.
///
/// # Errors
/// [`SlabError::OutOfRange`] when a depth does not fit a length; any refusal of
/// [`Shape::depths`].
pub fn underside_range(
    shape: &Shape,
    layers: &Layers,
) -> Result<Option<(Length, Length)>, SlabError> {
    let (top, under) = match (shape.top(), shape.depths(layers)?) {
        (Some(top), Depths::Edited(under)) => (top, under),
        (_, Depths::Sloped(_)) => {
            let (low, high) = shape.top_range();
            return Ok(Some((Length::from_steps(low), Length::from_steps(high))));
        }
        _ => return Ok(None),
    };
    let total = layers.total().steps();
    let mut range: Option<(i64, i64)> = None;
    for (face, corners) in top.faces().iter().zip(&under) {
        for (corner, depths) in face.corners.iter().zip(corners) {
            let depth = depths.last().map_or(total, |d| d.steps());
            let z = corner[2]
                .checked_add(total)
                .and_then(|z| z.checked_sub(depth))
                .ok_or(SlabError::OutOfRange)?;
            range = Some(range.map_or((z, z), |(low, high)| (low.min(z), high.max(z))));
        }
    }
    Ok(range.map(|(low, high)| (Length::from_steps(low), Length::from_steps(high))))
}

/// A shape-edited (piece A121) or sloped (piece A172) ceiling's read-only parameters beyond
/// [`ceiling_read_only`]: [`HIGHEST`] and [`LOWEST`], the exposed face's, from where its tie puts
/// it ([`underside_range`]). None for a ceiling whose top is neither.
///
/// # Errors
/// Those of [`underside_range`]; [`SlabError::Malformed`] never, for these fixed definitions.
pub fn ceiling_shape_read_only(
    shape: &Shape,
    layers: &Layers,
) -> Result<Vec<(Definition, Option<Value>)>, SlabError> {
    let Some((lowest, highest)) = underside_range(shape, layers)? else {
        return Ok(Vec::new());
    };
    let define = |id: &str, name: &str| {
        let id = Id::parse(id).map_err(|_| SlabError::Malformed(format!("{id:?} is not an ID")))?;
        Definition::new(id, name, Kind::Length, Holder::Instance)
            .map_err(|e| SlabError::Malformed(e.to_string()))
    };
    Ok(vec![
        (
            define(HIGHEST, "Highest point")?,
            Some(Value::Length(highest)),
        ),
        (define(LOWEST, "Lowest point")?, Some(Value::Length(lowest))),
    ])
}

fn count(n: u64) -> Result<Value, SlabError> {
    Ok(Value::number(Decimal::new(
        i64::try_from(n).map_err(|_| SlabError::OutOfRange)?,
        0,
    )))
}

/// A ceiling's read-only parameters, each with its value, in the order of the module header.
/// Mass has no value when it is not known; the two tile counts are there only when `tiles` is.
///
/// # Errors
/// [`SlabError::OutOfRange`] for a mass or a count beyond a decimal; [`SlabError::Malformed`]
/// never, for these fixed definitions.
pub fn ceiling_read_only(
    q: &Quantities,
    tiles: Option<Tiles>,
) -> Result<Vec<(Definition, Option<Value>)>, SlabError> {
    let define = |id: &str, name: &str, kind: Kind| {
        let id = Id::parse(id).map_err(|_| SlabError::Malformed(format!("{id:?} is not an ID")))?;
        Definition::new(id, name, kind, Holder::Instance)
            .map_err(|e| SlabError::Malformed(e.to_string()))
    };
    let kilograms = match q.mass_grams {
        Some(grams) => Some(Value::number(Decimal::new(
            i64::try_from(grams).map_err(|_| SlabError::OutOfRange)?,
            3,
        ))),
        None => None,
    };
    let mut rows = vec![
        (define(AREA, "Area", Kind::Area)?, Some(Value::Area(q.area))),
        (
            define(PERIMETER, "Perimeter", Kind::Length)?,
            Some(Value::Length(q.perimeter)),
        ),
        (
            define(THICKNESS, "Thickness", Kind::Length)?,
            Some(Value::Length(q.thickness)),
        ),
        (
            define(VOLUME, "Volume", Kind::Volume)?,
            Some(Value::Volume(q.volume)),
        ),
        (define(MASS, "Mass (kg)", Kind::Number)?, kilograms),
    ];
    if let Some(tiles) = tiles {
        rows.push((
            define(TILES, "Tiles", Kind::Number)?,
            Some(count(tiles.total())?),
        ));
        rows.push((
            define(TILES_CUT, "Tiles cut", Kind::Number)?,
            Some(count(tiles.cut)?),
        ));
    }
    Ok(rows)
}
