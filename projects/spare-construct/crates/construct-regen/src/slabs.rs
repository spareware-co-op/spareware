//! How a floor's recipe reads its layers from its floor type and has its boundary checked (job
//! 4.3, CON-A4-F4-P1). The regenerator fills a floor's recipe through this one module before it
//! is built, so a floor is built from what construct-slabs says it is.
//!
//! What it promises:
//! - A floor's recipe argument written `{"type":"layers"}` (construct-slabs' `layers_arg`) is
//!   filled, before the shape is built, with the layers of the element's floor type (its
//!   `@system.floor` block, construct-slabs' `layers_of`), and its stored boundary is checked and
//!   replaced by the loops the builders take (construct-slabs' `filled`; [`crate::floor_plan`]
//!   reads the result). A recipe that reads no type this way is returned as it is.
//! - A recipe that reads its type this way reads the document's parameter table and the type
//!   ([`reads_type`]): the regenerator lists both in its `reads` row, so a change to the type's
//!   layers builds every floor of it again, and a floor changed to another type is built with the
//!   new type's layers. Its level is read as every element's is ([`crate::levels`]): the floor's
//!   top face stands at its level's elevation plus its offset, which its built row holds.
//! - What a page shows of a floor ([`read_only_view`]), after the parameters its category has:
//!   its area, perimeter, thickness, volume and mass, and each layer's volume and mass
//!   (construct-slabs' `read_only` and `layer_read_only`), worked out from its boundary and its
//!   type each time it is read, never stored, each shown in the document's units and marked
//!   `read-only`; then a sloped floor's top face area, highest and lowest points, and each slab
//!   edge's length and volume (construct-slabs' `shape_read_only`, job 5.2), none of them for a
//!   flat floor without slab edges; a shape-edited floor's highest and lowest points, its variable
//!   layer's volume and mass with the top's rise in them (construct-slabs'
//!   `shape_layer_quantities`, job 14.15). Masses come from construct-materials' default library, the
//!   one a project reads
//!   until it keeps its own; a layer of a material the library lacks has no mass, and then nor
//!   has the floor. The openings and shafts that cut a floor (construct-openings, job 4.2) are more
//!   holes in the boundary the quantities are worked out of ([`read_only_view_cut`]), so the area,
//!   volume and mass of a cut floor are exact and no second formula is kept.
//! - The voids that the families on a floor or a ceiling cut in it (piece A146's review, a waste's
//!   recess, a light's hole) are taken from the layers they reach, not cut through it as a hole
//!   ([`read_only_view_recessed`]): each layer's volume and mass, the floor's, each downturn slab
//!   edge's volume and the area of the face it is measured on are net of them, exactly
//!   ([`crate::kernel::taken`], construct-slabs' `quantities_less`).
//!
//! Depends on construct-model (the recipe), construct-types (the type), construct-slabs (the
//! layers, the boundary, the filled form and the quantities), construct-materials (the library)
//! and construct-params (units). Nothing here is interim.

use crate::kernel::{Recess, Taken};
use crate::parameters::ParameterView;
use construct_materials::Materials;
use construct_model::element::Element;
use construct_model::geometry::{GeometryError, Recipe};
use construct_params::{Definition, Units, Value, Volume};
use construct_slabs::{
    ShapeQuantities, SlabError, ceiling_layers_of, ceiling_read_only, ceiling_shape_of,
    ceiling_shape_read_only, filled as slabs_filled, grid_of, is_ceiling, is_floor,
    layer_read_only, layers_of, quantities, quantities_less, read_only, reads_layers,
    shape_layer_quantities, shape_of, shape_quantities, shape_read_only, slab_layers_of,
};
use construct_types::ElementType;

fn failure(code: &str, message: String) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message,
    }
}

/// Whether a recipe is a floor's that reads its floor type's layers.
#[must_use]
pub fn reads_type(recipe: &Recipe) -> bool {
    crate::floor_plan::is_floor(recipe) && reads_layers(recipe)
}

/// The recipe a floor is built from: its layers read from its floor type `ty` and its boundary
/// checked and written as its loops. A recipe that reads no type ([`reads_type`]) is returned as
/// it is.
///
/// # Errors
/// A build failure, which is model state like any other: `NoFloorType` for a floor that names no
/// type, `BadFloorType` for a type that is not a floor type or whose layers do not read, and
/// `BadBoundary` for a boundary construct-slabs refuses, each in construct-slabs' words.
pub fn filled(recipe: &Recipe, ty: Option<&ElementType>) -> Result<Recipe, GeometryError> {
    if !reads_type(recipe) {
        return Ok(recipe.clone());
    }
    let Some(ty) = ty else {
        return Err(failure(
            "NoFloorType",
            "its layers are read from its floor type, and it names none".to_owned(),
        ));
    };
    let layers = slab_layers_of(ty)
        .map_err(|e: SlabError| failure("BadFloorType", format!("its type {}: {e}", ty.id())))?;
    slabs_filled(recipe, &layers).map_err(|e| failure("BadBoundary", e.to_string()))
}

/// Where a read-only value came from, as a page shows it: worked out, never set.
pub const READ_ONLY: &str = "read-only";

/// A floor's read-only parameters as a page shows them, as the module header says: the floor's
/// five, then each layer's volume and mass, top first. Not a floor, or one whose boundary or
/// type's layers cannot be read (its built row says why): none.
#[must_use]
pub fn read_only_view(
    element: &Element,
    ty: Option<&ElementType>,
    units: &Units,
) -> Vec<ParameterView> {
    read_only_view_cut(element, ty, units, &[])
}

/// [`read_only_view`] of a floor that `cuts` cut (the outlines of the openings and shafts that
/// pass through it, grid steps, its own frame): each is one more hole in every layer, so the
/// quantities are those of the floor after the cut. Cuts that do not pass the floor's own checks
/// show none, as a boundary that does not read does.
#[must_use]
pub fn read_only_view_cut(
    element: &Element,
    ty: Option<&ElementType>,
    units: &Units,
    cuts: &[Vec<[i64; 2]>],
) -> Vec<ParameterView> {
    view_of(element, ty, units, cuts, None)
}

/// [`read_only_view_cut`] of a floor or a ceiling that the voids `recesses` of the families on it
/// cut too ([`crate::kernel::recesses`]), net of them as the module header says. Voids whose
/// share cannot be worked out (a floor that does not read, more taken than a layer holds) show
/// none, as cuts that do not pass the floor's own checks do.
#[must_use]
pub fn read_only_view_recessed(
    element: &Element,
    ty: Option<&ElementType>,
    units: &Units,
    cuts: &[Vec<[i64; 2]>],
    recesses: &[Recess],
) -> Vec<ParameterView> {
    if recesses.is_empty() {
        return read_only_view_cut(element, ty, units, cuts);
    }
    match filled(&element.recipe, ty).and_then(|recipe| crate::kernel::taken(&recipe, recesses)) {
        Ok(taken) => view_of(element, ty, units, cuts, Some(&taken)),
        Err(_) => Vec::new(),
    }
}

/// [`read_only_view_cut`], net of what a family's voids take when `taken` is given.
fn view_of(
    element: &Element,
    ty: Option<&ElementType>,
    units: &Units,
    cuts: &[Vec<[i64; 2]>],
    taken: Option<&Taken>,
) -> Vec<ParameterView> {
    if is_ceiling(element) {
        return ceiling_view(element, ty, units, cuts, taken);
    }
    if !is_floor(element) {
        return Vec::new();
    }
    let rows = (|| {
        let shape = shape_of(&element.recipe)?;
        let boundary = if cuts.is_empty() {
            shape.boundary().clone()
        } else {
            construct_openings::with_cuts(shape.boundary(), cuts)?
        };
        let layers = layers_of(ty.ok_or(SlabError::NotAFloor("it names no type".to_owned()))?)?;
        // A shape-edited floor's variable layer holds what the top's rise adds or takes (job
        // 14.15); such a floor is never cut, so its uncut shape is read. A family's voids are cut
        // in a flat floor alone (the builders refuse any other).
        let library = Materials::default_metric();
        let q = match taken {
            Some(taken) => {
                quantities_less(&boundary, &layers, &library, &taken.layers, taken.area)?
            }
            None if cuts.is_empty() => shape_layer_quantities(&shape, &layers, &library)?,
            None => quantities(&boundary, &layers, &library)?,
        };
        let mut rows = read_only(&q)?;
        rows.extend(layer_read_only(&layers, &q)?);
        // A shaped floor that is cut is not built (the builders refuse it), so no number of its shape is
        // read off its uncut one.
        if cuts.is_empty() {
            let mut shaped = shape_quantities(&shape, &layers)?;
            if let Some(taken) = taken {
                less_edges(&mut shaped, taken)?;
            }
            rows.extend(shape_read_only(&shaped)?);
        }
        Ok::<_, SlabError>(rows)
    })();
    rows.map_or_else(
        |_| Vec::new(),
        |rows| {
            rows.into_iter()
                .map(|(def, value)| shown(&def, value, units))
                .collect()
        },
    )
}

/// A ceiling's read-only parameters as a page shows them (job A101): its area, perimeter,
/// thickness, volume and mass, and the tiles of its grid where they can be counted
/// ([`construct_slabs::Grid::tiles`]), worked out from its boundary, its type and its grid each
/// time, never stored, with `cuts` taken out as a floor's are. One whose boundary or type's layers
/// cannot be read shows none.
fn ceiling_view(
    element: &Element,
    ty: Option<&ElementType>,
    units: &Units,
    cuts: &[Vec<[i64; 2]>],
    taken: Option<&Taken>,
) -> Vec<ParameterView> {
    let rows = (|| {
        let shape = ceiling_shape_of(&element.recipe)?;
        let mut boundary = shape.boundary().clone();
        if !cuts.is_empty() {
            boundary = construct_openings::with_cuts(&boundary, cuts)?;
        }
        let layers =
            ceiling_layers_of(ty.ok_or(SlabError::NotACeiling("it names no type".to_owned()))?)?;
        // A shape-edited ceiling's layers follow its top, measured square to it (piece A121, as a
        // floor's are); such a ceiling is never cut, so its uncut shape is read.
        let library = Materials::default_metric();
        let q = match taken {
            Some(taken) => {
                quantities_less(&boundary, &layers, &library, &taken.layers, taken.area)?
            }
            None if cuts.is_empty() => shape_layer_quantities(&shape, &layers, &library)?,
            None => quantities(&boundary, &layers, &library)?,
        };
        let tiles = grid_of(&element.recipe)?.and_then(|grid| grid.tiles(&boundary).ok());
        let mut rows = ceiling_read_only(&q, tiles)?;
        if cuts.is_empty() {
            rows.extend(ceiling_shape_read_only(&shape, &layers)?);
        }
        Ok::<_, SlabError>(rows)
    })();
    rows.map_or_else(
        |_| Vec::new(),
        |rows| {
            rows.into_iter()
                .map(|(def, value)| shown(&def, value, units))
                .collect()
        },
    )
}

/// Each slab edge's volume in `q` less what `taken` takes from it.
fn less_edges(q: &mut ShapeQuantities, taken: &Taken) -> Result<(), SlabError> {
    for edge in &mut q.edges {
        if let Some((_, less)) = taken.edges.iter().find(|(id, _)| id == edge.edge.as_str()) {
            edge.volume = edge
                .volume
                .checked_sub(*less)
                .filter(|left| *left >= Volume::ZERO)
                .ok_or(SlabError::OutOfRange)?;
        }
    }
    Ok(())
}

/// One read-only parameter as a page shows it: a floor's, and a roof's ([`crate::roofs`]).
pub(crate) fn shown(def: &Definition, value: Option<Value>, units: &Units) -> ParameterView {
    ParameterView {
        id: def.id().to_string(),
        name: def.name().to_owned(),
        kind: def.kind().to_string(),
        holder: "instance",
        shown: value.as_ref().and_then(|v| def.format(v, units).ok()),
        value: value.map(|value| value.stored()),
        from: READ_ONLY,
        formula: None,
        reason: None,
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "tests"
)]
mod tests {
    use super::*;
    use construct_categories::CategoryTable;
    use construct_levels::Tie;
    use construct_materials::MaterialId;
    use construct_params::{Area, Length};
    use construct_slabs::{
        Boundary, Corner, EdgeQuantity, Edits, FloorLayer, Function, Layers, Point, TopArea,
        TopPoint, ceiling_record, floor_record, new_ceiling_type, new_floor_type, with_ceiling_top,
        with_top,
    };
    use kit_core::Id;

    /// Steps in a millimetre.
    const MM: i64 = 6400;

    fn i(text: &str) -> Id {
        Id::parse(text).unwrap()
    }

    /// 50 mm of screed over 150 mm of concrete.
    fn slab() -> Layers {
        let layer = |function: Function, thickness: i32, material: &str| {
            FloorLayer::new(
                function,
                Length::from_mm(thickness),
                MaterialId::parse(material).unwrap(),
            )
        };
        Layers::new(vec![
            layer(Function::Finish, 50, "screed-cement"),
            layer(Function::Structure, 150, "concrete-regular"),
        ])
        .unwrap()
    }

    /// The 4 m by 3 m rectangle, edges `e0` to `e3` anticlockwise from the origin.
    fn rect() -> Boundary {
        let at = |k: usize, x: i32, y: i32| Corner {
            id: Some(i(&format!("e{k}"))),
            at: Point::mm(x, y),
        };
        let corners = [
            at(0, 0, 0),
            at(1, 4000, 0),
            at(2, 4000, 3000),
            at(3, 0, 3000),
        ];
        Boundary::from_corners(&corners, &[]).unwrap()
    }

    /// construct-slabs' waste: one point in the middle 20 mm down, four falls to it.
    fn waste() -> Edits {
        Edits::new(
            vec![TopPoint {
                id: i("w"),
                at: Point::mm(2000, 1500),
                height: Length::from_mm(-20),
            }],
            vec![],
        )
        .unwrap()
    }

    fn tie() -> Tie {
        Tie {
            level: i("L-1"),
            offset: Length::from_mm(0),
        }
    }

    /// Floor `F-1` over [`rect`], of the floor type `slab` of [`slab`]'s layers, and its type.
    fn floor() -> (Element, ElementType) {
        let ty = new_floor_type(i("slab"), "Slab", &slab(), &CategoryTable::new()).unwrap();
        let record = floor_record(&i("F-1"), &i("doc"), "F-1", &i("slab"), &tie(), &rect());
        (record, ty)
    }

    /// Ceiling `C-1` over [`rect`], of the ceiling type `board` of [`slab`]'s layers, and its type.
    fn ceiling() -> (Element, ElementType) {
        let ty = new_ceiling_type(i("board"), "Board", &slab(), &CategoryTable::new()).unwrap();
        let record = ceiling_record(
            &i("C-1"),
            &i("doc"),
            "C-1",
            &i("board"),
            &tie(),
            &rect(),
            None,
        );
        (record, ty)
    }

    /// The stored value of the row `id` of `rows`.
    fn value(rows: &[ParameterView], id: &str) -> Option<String> {
        rows.iter()
            .find(|row| row.id == id)
            .and_then(|row| row.value.clone())
    }

    fn area_mm2(mm2: i64) -> String {
        Value::Area(Area::from_mm2(mm2)).stored()
    }

    fn volume_mm3(mm3: i64) -> String {
        Value::Volume(Volume::from_mm3(mm3)).stored()
    }

    /// A 1 m square cut, (1, 1) m to (2, 2) m, in grid steps.
    fn cut() -> Vec<[i64; 2]> {
        vec![
            [1000 * MM, 1000 * MM],
            [2000 * MM, 1000 * MM],
            [2000 * MM, 2000 * MM],
            [1000 * MM, 2000 * MM],
        ]
    }

    /// A floor or a ceiling cut by an opening reads back its area less the cut's square metre:
    /// 12 m2 less 1 m2.
    #[test]
    fn a_cut_floor_or_ceiling_reads_its_area_less_the_cut() {
        let units = Units::default();
        let (record, ty) = floor();
        let rows = read_only_view_cut(&record, Some(&ty), &units, &[cut()]);
        assert_eq!(value(&rows, "floor.area"), Some(area_mm2(11_000_000)));
        let (record, ty) = ceiling();
        let rows = read_only_view_cut(&record, Some(&ty), &units, &[cut()]);
        assert_eq!(value(&rows, "ceiling.area"), Some(area_mm2(11_000_000)));
    }

    /// A shape-edited floor or ceiling, uncut, reads back its layers measured square to its top
    /// (construct-slabs' `the_waste_floors_volumes_are_worked_by_hand`: the waste's 200 mm slab is
    /// 2.400166875 m3), not its plan area times its thickness (2.4 m3).
    #[test]
    fn a_shape_edited_floor_or_ceiling_reads_its_layers_square_to_its_top() {
        let units = Units::default();
        let (record, ty) = floor();
        let edited = with_top(record, Some(waste())).unwrap();
        let rows = read_only_view(&edited, Some(&ty), &units);
        assert_eq!(
            value(&rows, "floor.volume"),
            Some(volume_mm3(2_400_166_875))
        );
        let (record, ty) = ceiling();
        let edited = with_ceiling_top(record, Some(waste())).unwrap();
        let rows = read_only_view(&edited, Some(&ty), &units);
        assert_eq!(
            value(&rows, "ceiling.volume"),
            Some(volume_mm3(2_400_166_875))
        );
    }

    /// A floor with a family's recess in it, 100 mm square and 30 mm deep from its top face, reads
    /// back its area less the recess's square, which opens its top face, and its volume less the
    /// recess; with no recess, its whole.
    #[test]
    fn a_recessed_floor_reads_back_its_quantities_net_of_the_recess() {
        let units = Units::default();
        let (record, ty) = floor();
        let recess = Recess {
            key: "P-1".to_owned(),
            role: "cut.0".to_owned(),
            ring: vec![
                [1000 * MM, 1000 * MM],
                [1100 * MM, 1000 * MM],
                [1100 * MM, 1100 * MM],
                [1000 * MM, 1100 * MM],
            ],
            low: -30 * MM,
            high: 0,
        };
        let rows = read_only_view_recessed(&record, Some(&ty), &units, &[], &[recess]);
        assert_eq!(
            value(&rows, "floor.area"),
            Some(area_mm2(12_000_000 - 10_000))
        );
        assert_eq!(
            value(&rows, "floor.volume"),
            Some(volume_mm3(2_400_000_000 - 300_000))
        );
        let whole = read_only_view_recessed(&record, Some(&ty), &units, &[], &[]);
        assert_eq!(value(&whole, "floor.area"), Some(area_mm2(12_000_000)));
        assert_eq!(
            value(&whole, "floor.volume"),
            Some(volume_mm3(2_400_000_000))
        );
    }

    /// Each slab edge's volume is less what is taken from that edge, found by its ID, and an edge
    /// nothing takes from keeps its own; more taken than an edge holds is out of range.
    #[test]
    fn an_edges_volume_is_less_what_is_taken_from_it() {
        let edge = |id: &str| EdgeQuantity {
            edge: i(id),
            kind: "downturn",
            length: Length::from_mm(4000),
            volume: Volume::from_mm3(1_000_000),
        };
        let mut q = ShapeQuantities {
            sloped: false,
            edited: false,
            top_area: TopArea {
                area: Area::ZERO,
                exact: true,
            },
            lowest: Length::from_mm(-600),
            highest: Length::from_mm(0),
            edges: vec![edge("e0"), edge("e2")],
        };
        let taken = Taken {
            layers: Vec::new(),
            edges: vec![("e2".to_owned(), Volume::from_mm3(300_000))],
            area: Area::ZERO,
        };
        less_edges(&mut q, &taken).unwrap();
        let left: Vec<Volume> = q.edges.iter().map(|e| e.volume).collect();
        assert_eq!(
            left,
            [Volume::from_mm3(1_000_000), Volume::from_mm3(700_000)]
        );
        let too_much = Taken {
            edges: vec![("e0".to_owned(), Volume::from_mm3(1_000_001))],
            ..taken
        };
        assert!(matches!(
            less_edges(&mut q, &too_much),
            Err(SlabError::OutOfRange)
        ));
    }
}
