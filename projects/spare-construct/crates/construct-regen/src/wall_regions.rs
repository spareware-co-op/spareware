//! A wall whose type's layers change up its height (job 28.35, piece A260; construct-standard
//! 02-walls, "Vertical structure", read from the other program's 2027 on 12 Dec 2026): its type's
//! regions (construct-walls' [`construct_walls::Region`]) laid across the wall where its layers'
//! faces lie and up it at its height, each built as a solid of its owning layer's function and
//! material between its two faces, from its bottom to its top.
//!
//! The filled recipe's [`REGIONS`] argument holds them, filled from the wall's type by
//! construct-regen's `walls` (`arg`) and never stored with the wall. Each region:
//! `{"layer":<owner>,"exterior":<length>,"interior":<length>,"up":[<rise>,<rise>]}`, its two faces
//! offsets from the reference line as a layer's are (positive toward the exterior), its bottom and
//! its top each `{"base":<length>}` (up from the wall's base) or `{"top":<length>}` (down from its
//! top), and `"extends"` (`top`, `bottom` or `both`) only where it runs past the wall's edge by the
//! wall's own extension, as a layer does.
//!
//! At the wall's height each rise is a height above its base ([`columns`]). A wall no taller than
//! its type's least height, the farthest rise from its base and the farthest from its top added, is
//! refused in the other program's words ("Wall is shorter than minimum height allowed by its type.
//! It is 2000 and must be at least 2096."), as construct-walls' `Assembly::pieces` is.
//!
//! Built here: a straight, upright wall that has nothing attached, wraps nothing and is not a part
//! of a stacked wall, alone or joined with the straight walls it meets (piece A261): where a wall
//! at a joint has regions, every wall of the joint is joined band by band up its height
//! (construct-walls' `joins::bands`, read from the other program's 2027 on 12 Dec 2026), and each
//! of its columns is a band's layer, of the band's pieces ([`columns`]). The rest is refused by
//! name until it is read in the other program and built ([`holds`], construct-plan job 28.35).
//!
//! Depends on construct-walls (the regions and their words), construct-params (the stored length)
//! and construct-model (recipes). Nothing here is interim.

use construct_model::geometry::GeometryError;
use construct_params::{Length, Value};
use construct_walls::{Assembly, Edge, Extends, Offsets, Rise, WallError};
use serde_json::{Map, Value as Json, json};

use crate::wall_plan::{Extension, Joints, Layered, Strip, stored_length};

/// The recipe argument a wall's regions are filled into (the module header).
pub const REGIONS: &str = "regions";

/// A region of a wall whose type's layers change up its height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The layer that owns it, by index from the exterior face.
    pub layer: usize,
    /// It as a layer is: its owner's function, material and priority, its own two faces and where
    /// it extends.
    pub strip: Strip,
    /// Its bottom and its top, each from the wall's base or down from its top, as construct-walls
    /// keeps them.
    pub up: [Rise; 2],
}

/// One solid of a layered wall as it is built: a layer from the wall's base to its top, a region
/// between its own bottom and top, or where its joints are made band by band a band's layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column<'a> {
    /// The layer it is, or the layer that owns it.
    pub at: usize,
    /// What it is built as.
    pub strip: &'a Strip,
    /// Its bottom and its top above the wall's base, in steps, where they are not the wall's own;
    /// `None` from the base to the top.
    pub up: Option<[i64; 2]>,
    /// Where its wall's joints are made band by band (piece A261): the band's joints and its place
    /// among their layers, whose pieces it is built of; `None` builds it of its wall's own joints.
    pub band: Option<(&'a Joints, usize)>,
}

fn fault(code: &str, message: impl Into<String>) -> GeometryError {
    GeometryError {
        code: code.to_owned(),
        message: message.into(),
    }
}

/// The [`REGIONS`] argument of a wall of `assembly` whose layer faces `offsets` lays: none for a
/// type whose layers run its whole height.
///
/// # Errors
/// Why a region cannot be listed, in words.
pub(crate) fn arg(assembly: &Assembly, offsets: &Offsets) -> Result<Option<Json>, String> {
    if assembly.regions().is_empty() {
        return Ok(None);
    }
    let faces = offsets.faces();
    let (Some(first), Some(last)) = (faces.first(), faces.last()) else {
        return Err("its layers have no faces".to_owned());
    };
    // A depth from the exterior face, as an offset from the reference line.
    let outward = first >= last;
    let face = |depth: Length| {
        if outward {
            first.checked_sub(depth)
        } else {
            first.checked_add(depth)
        }
        .ok_or_else(|| "a region's face is beyond the grid".to_owned())
    };
    let rise = |rise: Rise| {
        let edge = match rise.from {
            Edge::Base => "base",
            Edge::Top => "top",
        };
        json!({ edge: Value::Length(rise.by).stored() })
    };
    let mut listed = Vec::with_capacity(assembly.regions().len());
    for region in assembly.regions() {
        let [near, far] = region.across;
        let mut out = json!({
            "layer": region.layer,
            "exterior": Value::Length(face(near)?).stored(),
            "interior": Value::Length(face(far)?).stored(),
            "up": [rise(region.up[0]), rise(region.up[1])],
        });
        if !region.extends.is_none()
            && let Some(object) = out.as_object_mut()
        {
            object.insert("extends".to_owned(), json!(region.extends.key()));
        }
        listed.push(out);
    }
    Ok(Some(Json::Array(listed)))
}

/// The regions a filled recipe's [`REGIONS`] argument lists, of a wall whose layers are `layers`:
/// none when it is left out.
///
/// # Errors
/// `BadRegions` for a region that is not as the module header says, of a layer the wall lacks, or
/// with no thickness.
pub fn read(value: Option<&Json>, layers: &[Strip]) -> Result<Vec<Region>, GeometryError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let bad = |why: String| fault("BadRegions", why);
    let listed = value
        .as_array()
        .filter(|listed| !listed.is_empty())
        .ok_or_else(|| bad("regions lists the regions of the wall's type".to_owned()))?;
    let mut regions = Vec::with_capacity(listed.len());
    for (k, region) in listed.iter().enumerate() {
        let object = region
            .as_object()
            .ok_or_else(|| bad(format!("region {k} is not an object")))?;
        let layer = object
            .get("layer")
            .and_then(Json::as_u64)
            .and_then(|at| usize::try_from(at).ok())
            .ok_or_else(|| bad(format!("region {k} names no layer")))?;
        let owner = layers.get(layer).ok_or_else(|| {
            bad(format!(
                "region {k}'s layer {layer} is not one of the wall's"
            ))
        })?;
        let up = match object.get("up").and_then(Json::as_array).map(Vec::as_slice) {
            Some([bottom, top]) => [rise_of(bottom, k)?, rise_of(top, k)?],
            _ => {
                return Err(bad(format!(
                    "region {k}'s up is not its bottom and its top"
                )));
            }
        };
        let extends = match object.get("extends") {
            None => Extends::None,
            Some(given) => given
                .as_str()
                .and_then(Extends::from_key)
                .filter(|extends| !extends.is_none())
                .ok_or_else(|| bad(format!("region {k}'s extends is not top, bottom or both")))?,
        };
        let strip = Strip {
            function: owner.function.clone(),
            material: owner.material.clone(),
            exterior: stored_length(object.get("exterior"), "a region's exterior")?,
            interior: stored_length(object.get("interior"), "a region's interior")?,
            priority: owner.priority,
            extends,
        };
        if strip.thickness() == 0 {
            return Err(bad(format!("region {k} has no thickness")));
        }
        regions.push(Region { layer, strip, up });
    }
    Ok(regions)
}

/// A rise as `{"base":<length>}` or `{"top":<length>}`.
fn rise_of(value: &Json, k: usize) -> Result<Rise, GeometryError> {
    let object: Option<&Map<String, Json>> = value.as_object().filter(|o| o.len() == 1);
    let (from, by) = match object.and_then(|o| o.iter().next()) {
        Some((edge, by)) if edge == "base" => (Edge::Base, by),
        Some((edge, by)) if edge == "top" => (Edge::Top, by),
        _ => {
            return Err(fault(
                "BadRegions",
                format!("region {k}'s rise is not {{\"base\":<length>}} or {{\"top\":<length>}}"),
            ));
        }
    };
    let by = stored_length(Some(by), "a region's rise")?;
    if by < 0 {
        return Err(fault("BadRegions", format!("region {k}'s rise is below 0")));
    }
    Ok(Rise {
        from,
        by: Length::from_steps(by),
    })
}

/// Whether `wall`'s regions, or its joints band by band, can be built: refused by name for a wall
/// with regions that is slanted, has something attached, wraps or is joined with a curved wall
/// (its joints then are not made band by band), and for a wall joined band by band that is
/// attached or has layers run past its top or base (the module header). A wall with neither holds.
///
/// # Errors
/// `RegionsNotYet`, naming what is not built yet.
pub fn holds(wall: &Layered) -> Result<(), GeometryError> {
    let banded = wall.joined.as_ref().is_some_and(|j| !j.bands.is_empty());
    let mine = !wall.regions.is_empty();
    if !mine && !banded {
        return Ok(());
    }
    let what = if wall.slant != 0 {
        "slanted"
    } else if wall.attached.is_some() {
        "attached at its top or base"
    } else if mine && wall.wrap.is_some() {
        "wrapping its layers"
    } else if mine && wall.joined.is_some() && !banded {
        "joined with a curved wall"
    } else if banded && wall.extension != Extension::default() {
        "with its layers run past its top or base"
    } else {
        return Ok(());
    };
    let whose = if mine {
        "a wall whose type's layers change up its height"
    } else {
        "a wall joined to a wall whose type's layers change up its height"
    };
    Err(fault(
        "RegionsNotYet",
        format!("{whose}, {what}, is not built yet (job 28.35)"),
    ))
}

/// The least height a wall of `regions` takes, in steps: the farthest rise from its base and the
/// farthest from its top added (construct-walls' `Assembly::least_height`); a wall must be taller.
fn least(regions: &[Region]) -> Option<i64> {
    let farthest = |edge: Edge| {
        regions
            .iter()
            .flat_map(|region| region.up)
            .filter(|rise| rise.from == edge)
            .map(|rise| rise.by.steps())
            .max()
            .unwrap_or(0)
    };
    farthest(Edge::Base).checked_add(farthest(Edge::Top))
}

/// The solids `wall` is built of: each layer from its base to its top, or, where its type's layers
/// change up its height, each region between its own bottom and top at the wall's height.
///
/// # Errors
/// `ShorterThanType` for a wall no taller than its type's least height, in the other program's
/// words; `BadRegions` for a region whose top is not above its bottom; `TooBig` beyond the grid.
pub fn columns(wall: &Layered) -> Result<Vec<Column<'_>>, GeometryError> {
    if wall.regions.is_empty() {
        return Ok(wall
            .layers
            .iter()
            .enumerate()
            .map(|(at, strip)| Column {
                at,
                strip,
                up: None,
                band: None,
            })
            .collect::<Vec<_>>())
        .and_then(|own| banded(wall, own));
    }
    let too_big = || fault("TooBig", "a region's height is beyond the grid");
    let least = least(&wall.regions).ok_or_else(too_big)?;
    let height = Length::from_steps(wall.height);
    if wall.height <= least {
        let least = Length::from_steps(least);
        return Err(fault(
            "ShorterThanType",
            WallError::ShorterThanType { height, least }.to_string(),
        ));
    }
    let mut out = Vec::with_capacity(wall.regions.len());
    for (k, region) in wall.regions.iter().enumerate() {
        let [Some(low), Some(high)] = region.up.map(|rise| rise.at(height).map(Length::steps))
        else {
            return Err(too_big());
        };
        if high <= low {
            return Err(fault(
                "BadRegions",
                format!("region {k}'s top is not above its bottom in this wall"),
            ));
        }
        out.push(Column {
            at: region.layer,
            strip: &region.strip,
            up: ([low, high] != [0, wall.height]).then_some([low, high]),
            band: None,
        });
    }
    banded(wall, out)
}

/// `own`, a wall's columns, or where its joints are made band by band (piece A261), each band's
/// layers in their place: each from the band's bottom to its top, of the band's pieces, as a region
/// of the wall or as a layer of a wall without regions.
///
/// # Errors
/// `BadJoins` for a band that names a slot the wall has not.
fn banded<'a>(wall: &'a Layered, own: Vec<Column<'a>>) -> Result<Vec<Column<'a>>, GeometryError> {
    let Some(joints) = wall.joined.as_ref().filter(|j| !j.bands.is_empty()) else {
        return Ok(own);
    };
    let mut out = Vec::new();
    for band in &joints.bands {
        for (k, &slot) in band.slots.iter().enumerate() {
            let named = if wall.regions.is_empty() {
                wall.layers.get(slot).map(|strip| (slot, strip))
            } else {
                wall.regions.get(slot).map(|r| (r.layer, &r.strip))
            };
            let (at, strip) = named.ok_or_else(|| {
                fault(
                    "BadJoins",
                    format!("a band names slot {slot}, which the wall has not"),
                )
            })?;
            out.push(Column {
                at,
                strip,
                up: ([band.from, band.to] != [0, wall.height]).then_some([band.from, band.to]),
                band: Some((&band.joints, k)),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    reason = "tests; the rules are for the crate's own code"
)]
mod tests {
    use super::*;
    use construct_model::geometry::Recipe;
    use construct_walls::{Function, Layer, LocationLine};

    const MM: i64 = 6_400;

    fn q0(mm: i64) -> String {
        Value::Length(Length::from_steps(mm * MM)).stored()
    }

    fn mm(mm: i64) -> Length {
        Length::from_steps(mm * MM)
    }

    fn rise(edge: &str, mm: i64) -> Json {
        json!({ edge: q0(mm) })
    }

    /// A 3000 mm wall along x: a 20 mm finish and 200 mm of structure, the exterior face 110 mm
    /// to the right of its line, with `regions` as its argument (left out where `None`).
    fn recipe(regions: Option<Json>) -> Recipe {
        let mut args = json!({
            "start": [q0(0), q0(0)],
            "end": [q0(4000), q0(0)],
            "height": q0(3000),
            "layers": [
                {"function": "finish", "material": "cladding", "exterior": q0(110), "interior": q0(90)},
                {"function": "structure", "material": "concrete", "exterior": q0(90), "interior": q0(-110)},
            ],
        });
        if let Some(regions) = regions {
            args["regions"] = regions;
        }
        Recipe::construct(crate::wall_plan::OP, serde_json::from_value(args).unwrap())
    }

    /// The structure's lower 1000 mm given to the finish, as the other program's Assign Layers
    /// does: the finish's own strip, the band, and the structure over it.
    fn banded() -> Json {
        json!([
            {"layer": 0, "exterior": q0(110), "interior": q0(90), "up": [rise("base", 0), rise("top", 0)]},
            {"layer": 0, "exterior": q0(90), "interior": q0(-110), "up": [rise("base", 0), rise("base", 1000)], "extends": "bottom"},
            {"layer": 1, "exterior": q0(90), "interior": q0(-110), "up": [rise("base", 1000), rise("top", 0)]},
        ])
    }

    /// The type's regions are filled at the wall's faces: each depth from the exterior face an
    /// offset from the line (here the exterior face, so the faces run 0, -20 and -220 mm), each
    /// rise from its edge, `extends` only where it extends; a type with none fills none.
    #[test]
    fn a_types_regions_are_filled_at_the_walls_faces() {
        let layers = vec![
            Layer::new(
                Function::Finish,
                mm(20),
                construct_materials::MaterialId::parse("cladding").unwrap(),
                false,
            ),
            Layer::new(
                Function::Structure,
                mm(200),
                construct_materials::MaterialId::parse("concrete").unwrap(),
                false,
            ),
        ];
        let plain = Assembly::new(layers, 1, 2).unwrap();
        let on = |a: &Assembly, line| a.offsets(line, false).unwrap();
        assert_eq!(
            arg(&plain, &on(&plain, LocationLine::ExteriorFinishFace)),
            Ok(None)
        );
        let region = |layer: usize, across: [i64; 2], up: [Rise; 2], extends: Extends| {
            construct_walls::Region {
                layer,
                across: across.map(mm),
                up,
                extends,
            }
        };
        let base = |mm: i64| Rise {
            from: Edge::Base,
            by: self::mm(mm),
        };
        let banded = plain
            .with_regions(vec![
                region(0, [0, 20], [Rise::BASE, Rise::TOP], Extends::None),
                region(0, [20, 220], [Rise::BASE, base(1000)], Extends::Bottom),
                region(1, [20, 220], [base(1000), Rise::TOP], Extends::None),
            ])
            .unwrap();
        let filled = arg(&banded, &on(&banded, LocationLine::ExteriorFinishFace))
            .unwrap()
            .unwrap();
        assert_eq!(
            filled,
            json!([
                {"layer": 0, "exterior": q0(0), "interior": q0(-20), "up": [rise("base", 0), rise("top", 0)]},
                {"layer": 0, "exterior": q0(-20), "interior": q0(-220), "up": [rise("base", 0), rise("base", 1000)], "extends": "bottom"},
                {"layer": 1, "exterior": q0(-20), "interior": q0(-220), "up": [rise("base", 1000), rise("top", 0)]},
            ])
        );
        // Flipped, the exterior face is on the other side and the faces run the other way.
        let flipped = arg(
            &banded,
            &banded
                .offsets(LocationLine::ExteriorFinishFace, true)
                .unwrap(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(flipped[1]["interior"], json!(q0(220)));
    }

    /// A filled recipe's regions are read with their owner's function and material and their own
    /// faces and extension; left out, there are none, and the wall is its layers.
    #[test]
    fn a_recipes_regions_are_read() {
        let wall = Layered::of(&recipe(Some(banded()))).unwrap();
        assert_eq!(wall.regions.len(), 3);
        let band = &wall.regions[1];
        assert_eq!(band.layer, 0);
        assert_eq!(
            (band.strip.material.as_str(), band.strip.function.as_str()),
            ("cladding", "finish")
        );
        assert_eq!(
            (band.strip.exterior, band.strip.interior),
            (90 * MM, -110 * MM)
        );
        assert_eq!(band.strip.extends, Extends::Bottom);
        assert_eq!(
            band.up[1],
            Rise {
                from: Edge::Base,
                by: mm(1000)
            }
        );
        assert_eq!(wall.regions[2].up[1], Rise::TOP);
        let plain = Layered::of(&recipe(None)).unwrap();
        assert_eq!(plain.regions, Vec::new());
        let columns = columns(&plain).unwrap();
        assert_eq!(columns.len(), 2);
        assert!(
            columns
                .iter()
                .enumerate()
                .all(|(at, c)| c.at == at && c.up.is_none())
        );
    }

    /// Anything but the module header's spelling is refused, naming the region.
    #[test]
    fn a_region_not_as_written_is_refused() {
        let refused = |regions: Json| Layered::of(&recipe(Some(regions))).unwrap_err();
        let one = |change: &dyn Fn(&mut Json)| {
            let mut regions = banded();
            change(&mut regions[1]);
            refused(regions)
        };
        let cases: Vec<(GeometryError, &str)> = vec![
            (
                refused(json!([])),
                "regions lists the regions of the wall's type",
            ),
            (
                refused(json!({})),
                "regions lists the regions of the wall's type",
            ),
            (one(&|r| *r = json!(1)), "region 1 is not an object"),
            (one(&|r| r["layer"] = json!("0")), "region 1 names no layer"),
            (
                one(&|r| r["layer"] = json!(2)),
                "region 1's layer 2 is not one of the wall's",
            ),
            (
                one(&|r| r["up"] = json!([rise("base", 0)])),
                "region 1's up is not its bottom and its top",
            ),
            (
                one(&|r| r["up"] = json!("base")),
                "region 1's up is not its bottom and its top",
            ),
            (
                one(&|r| r["extends"] = json!("none")),
                "region 1's extends is not top, bottom or both",
            ),
            (
                one(&|r| r["extends"] = json!("up")),
                "region 1's extends is not top, bottom or both",
            ),
            (
                one(&|r| r["interior"] = json!(q0(90))),
                "region 1 has no thickness",
            ),
            (
                one(&|r| r["up"][1] = json!({"side": q0(1000)})),
                "region 1's rise is not {\"base\":<length>} or {\"top\":<length>}",
            ),
            (
                one(&|r| r["up"][1] = json!({"base": q0(1000), "top": q0(0)})),
                "region 1's rise is not {\"base\":<length>} or {\"top\":<length>}",
            ),
            (
                one(&|r| r["up"][1] = json!(q0(1000))),
                "region 1's rise is not {\"base\":<length>} or {\"top\":<length>}",
            ),
            (
                one(&|r| r["up"][1] = json!({"base": q0(-1)})),
                "region 1's rise is below 0",
            ),
        ];
        for (error, message) in cases {
            assert_eq!(
                (error.code.as_str(), error.message.as_str()),
                ("BadRegions", message)
            );
        }
        let unread = one(&|r| r["exterior"] = json!(90));
        assert_eq!(unread.code, "MissingArgument");
    }

    /// A wall with regions that is joined, attached, wrapping or slanted is refused by name; with
    /// none, each of those holds as before.
    #[test]
    fn what_is_not_built_yet_is_refused_by_name() {
        let wall = Layered::of(&recipe(Some(banded()))).unwrap();
        assert_eq!(holds(&wall), Ok(()));
        let joined = Layered {
            joined: Some(crate::wall_plan::Joints {
                layers: Vec::new(),
                outline: Vec::new(),
                top: None,
                solid: None,
                lines: None,
                bands: Vec::new(),
            }),
            ..wall.clone()
        };
        let attached = Layered {
            attached: Some(crate::wall_plan::Attachments {
                tops: Vec::new(),
                bases: Vec::new(),
            }),
            ..wall.clone()
        };
        let wrapping = Layered {
            wrap: Some(crate::wall_plan::Wrap {
                ends: construct_walls::AtEnds::Exterior,
                inserts: construct_walls::AtInserts::None,
                layers: vec![true, false],
                core: (1, 2),
                off: [false, false],
            }),
            ..wall.clone()
        };
        let slanted = Layered {
            slant: 1,
            ..wall.clone()
        };
        for (wall, what) in [
            (&joined, "joined with a curved wall"),
            (&attached, "attached at its top or base"),
            (&wrapping, "wrapping its layers"),
            (&slanted, "slanted"),
        ] {
            let refused = holds(wall).unwrap_err();
            assert_eq!(refused.code, "RegionsNotYet");
            assert_eq!(
                refused.message,
                format!(
                    "a wall whose type's layers change up its height, {what}, is not built yet (job 28.35)"
                )
            );
            let plain = Layered {
                regions: Vec::new(),
                ..wall.clone()
            };
            assert_eq!(holds(&plain), Ok(()));
        }
    }

    /// At the wall's height each rise is a height above its base: a region from the base to the
    /// top is the wall's whole height (`None`); a region whose top comes to or below its bottom in
    /// this wall is refused, and so is a wall no taller than the farthest rises added.
    #[test]
    fn the_columns_at_the_walls_height() {
        let wall = Layered::of(&recipe(Some(banded()))).unwrap();
        let ups: Vec<(usize, Option<[i64; 2]>)> = columns(&wall)
            .unwrap()
            .iter()
            .map(|c| (c.at, c.up))
            .collect();
        assert_eq!(
            ups,
            [
                (0, None),
                (0, Some([0, 1000 * MM])),
                (1, Some([1000 * MM, 3000 * MM]))
            ]
        );
        let mut upside = banded();
        upside[1]["up"] = json!([rise("base", 1000), rise("base", 500)]);
        upside[2]["up"] = json!([rise("base", 0), rise("top", 0)]);
        let upside = Layered::of(&recipe(Some(upside))).unwrap();
        let refused = columns(&upside).unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            (
                "BadRegions",
                "region 1's top is not above its bottom in this wall"
            )
        );
        let mut tall = banded();
        tall[2]["up"] = json!([rise("base", 1000), rise("top", 2000)]);
        tall[1]["up"] = json!([rise("base", 0), rise("base", 1000)]);
        let short = Layered::of(&recipe(Some(tall))).unwrap();
        let refused = columns(&short).unwrap_err();
        assert_eq!(
            (refused.code.as_str(), refused.message.as_str()),
            (
                "ShorterThanType",
                "Wall is shorter than minimum height allowed by its type. It is 3000 and must be at least 3000."
            )
        );
    }
}
