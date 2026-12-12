//! Walls whose type's layers change up their height on an engine (job 28.35, piece A260: the
//! other program's vertical structure, read from its 2027 on 12 Dec 2026): a wall 4000 mm along x
//! and 2700 mm high, a 20 mm exterior finish (cladding), 200 mm of structure (concrete) and a 40 mm
//! interior finish (plaster) about its line, the exterior face 130 mm to its right. Its type gives
//! the structure's lower 1000 mm to the exterior finish (a band of cladding the structure's depth)
//! and the interior finish's top 600 mm to the structure, as the other program's Assign Layers
//! does. Every corner is on a whole millimetre, so every volume is exact.

use super::{
    at, built, closed_mesh_six_volume, door_of, hosted, hosting, kernel, layered_wall, part_mesh,
    q0,
};
use construct_model::geometry::{Mesh, Recipe};
use engine_geometry::value::engine::Engine;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Grid steps in a millimetre on the kernel's grid.
const MM: i64 = 6_400;

/// The three layers, from the exterior face.
const LAYERS: [(&str, &str, i64); 3] = [
    ("finish", "cladding", 20 * MM),
    ("structure", "concrete", 200 * MM),
    ("finish", "plaster", 40 * MM),
];

/// A rise from the wall's base (`"base"`) or down from its top (`"top"`), in millimetres.
fn rise(edge: &str, mm: i64) -> Value {
    json!({ edge: q0(mm * MM) })
}

/// The regions, each its owner, its depths from the exterior face in millimetres, and its bottom
/// and top: the cladding's own strip, the band of cladding the structure's depth under 1000 mm,
/// the concrete above it, the concrete the interior finish's depth in the top 600 mm, and the
/// plaster under that.
pub fn regions() -> Value {
    let region = |layer: usize, [near, far]: [i64; 2], up: [Value; 2]| {
        json!({
            "layer": layer,
            "exterior": q0((130 - near) * MM),
            "interior": q0((130 - far) * MM),
            "up": up,
        })
    };
    json!([
        region(0, [0, 20], [rise("base", 0), rise("top", 0)]),
        region(0, [20, 220], [rise("base", 0), rise("base", 1000)]),
        region(1, [20, 220], [rise("base", 1000), rise("top", 0)]),
        region(1, [220, 260], [rise("top", 600), rise("top", 0)]),
        region(2, [220, 260], [rise("base", 0), rise("top", 600)]),
    ])
}

/// The wall `height` mm high with [`regions`].
pub fn with_regions(height: i64) -> Recipe {
    let mut wall = layered_wall([0, 0], [4000, 0], height, &LAYERS);
    wall.args.insert("regions".to_owned(), regions());
    wall
}

/// The heights of the points a mesh's triangles use.
fn used(mesh: &Mesh) -> BTreeSet<i64> {
    mesh.indices
        .iter()
        .map(|&i| mesh.positions[i as usize * 3 + 2])
        .collect()
}

/// Each region is a closed solid of its owner's material from its own bottom to its own top, of
/// exactly its volume: the band of cladding the structure's depth from the base to 1000 mm, the
/// concrete over it to the top, the concrete the plaster's depth over 2100 mm and the plaster
/// under it. The plan lists each region's strip with its own bottom and top where they are not the
/// wall's, so a plan draws the one its cut plane crosses; the stand-in builds the same parts,
/// plan and bounds. The quantities count each region to the layer that owns it, a door's cut by
/// the part of its height within each region.
pub fn a_walls_regions_stand_from_their_own_bottom_to_their_own_top<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = with_regions(2700);
    let b = built(&k, &wall);
    let fine = &b.displays[0];
    let expected = [
        ("cladding", 20 * 4000 * 2700, [0, 2700], None),
        ("cladding", 200 * 4000 * 1000, [0, 1000], Some([0, 1000])),
        (
            "concrete",
            200 * 4000 * 1700,
            [1000, 2700],
            Some([1000, 2700]),
        ),
        (
            "concrete",
            40 * 4000 * 600,
            [2100, 2700],
            Some([2100, 2700]),
        ),
        ("plaster", 40 * 4000 * 2100, [0, 2100], Some([0, 2100])),
    ];
    assert_eq!(fine.parts.len(), expected.len());
    assert_eq!(fine.plan.len(), expected.len());
    // The exterior face is to the right of the line, at y = -130 mm.
    let faces = [[-130, -110], [-110, 90], [-110, 90], [90, 130], [90, 130]];
    for (at, (material, volume, heights, up)) in expected.into_iter().enumerate() {
        let mesh = part_mesh(fine, at);
        assert_eq!(fine.parts[at].material, material, "region {at}");
        assert_eq!(closed_mesh_six_volume(&mesh), 6 * volume, "region {at}");
        assert_eq!(used(&mesh), BTreeSet::from(heights), "region {at}");
        let plan = &fine.plan[at];
        assert_eq!(
            (plan.material.as_str(), plan.up),
            (material, up),
            "region {at}"
        );
        let [outer, inner] = faces[at];
        let ys: BTreeSet<i64> = plan.outline.iter().map(|p| p[1]).collect();
        assert_eq!(ys, BTreeSet::from([outer, inner]), "region {at}");
        assert_eq!(plan.outline, fine.parts[at].outline, "region {at}");
    }
    assert_eq!(b.bounds.min, [0, -130, 0]);
    assert_eq!(b.bounds.max, [4000, 130, 2700]);
    let stand_in = construct_regen::geometry().build(&wall).unwrap();
    assert_eq!(stand_in.bounds, b.bounds);
    assert_eq!(stand_in.displays[0].plan, fine.plan);
    let materials = |d: &construct_model::geometry::Display| -> Vec<String> {
        d.parts.iter().map(|p| p.material.clone()).collect()
    };
    assert_eq!(materials(&stand_in.displays[0]), materials(fine));
    let read = construct_regen::wall_measure::quantities(
        &construct_regen::wall_plan::Layered::of(&wall).unwrap(),
        [0, 0],
        &[],
    )
    .unwrap();
    let volumes: Vec<construct_params::Volume> = read.layers.iter().map(|l| l.volume).collect();
    let mm3 = construct_params::Volume::from_mm3;
    assert_eq!(
        volumes,
        [
            mm3(20 * 4000 * 2700 + 200 * 4000 * 1000),
            mm3(200 * 4000 * 1700 + 40 * 4000 * 600),
            mm3(40 * 4000 * 2100),
        ]
    );
    assert_eq!(read.volume, mm3(260 * 4000 * 2700));
    // A 900 by 2100 mm door to the floor at x 2500 mm comes off each region by the part of its
    // height within it.
    let door = construct_regen::inserts::Insert {
        id: kit_core::Id::parse("D-1").unwrap(),
        who: "door D-1".to_owned(),
        host: kit_core::Id::parse("W-1").unwrap(),
        level: None,
        axis: 0,
        low: 2050 * MM,
        high: 2950 * MM,
        foot: 0,
        head: 2100 * MM,
        reach: [2050 * MM, 2950 * MM],
    };
    let read = construct_regen::wall_measure::quantities(
        &construct_regen::wall_plan::Layered::of(&wall).unwrap(),
        [0, 0],
        &[door],
    )
    .unwrap();
    let volumes: Vec<construct_params::Volume> = read.layers.iter().map(|l| l.volume).collect();
    assert_eq!(
        volumes,
        [
            mm3(20 * (4000 * 2700 - 900 * 2100) + 200 * (4000 * 1000 - 900 * 1000)),
            mm3(200 * (4000 * 1700 - 900 * 1100) + 40 * 4000 * 600),
            mm3(40 * (4000 * 2100 - 900 * 2100)),
        ]
    );
}

/// A 900 by 2100 mm door to the floor at x 2500 mm is cut from each region it reaches, by the part
/// of its height within the region: the band of cladding loses 1000 mm of it, the concrete above
/// 1100 mm, the plaster all 2100 mm, and the concrete over 2100 mm none.
pub fn a_door_cuts_each_region_by_its_height_within_it<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let wall = with_regions(2700);
    let door = door_of(900, 2100, "x");
    let cut = hosting(&k, &wall, &[hosted("D-1", &door, at(&k, [2500, -150, 0]))]);
    let fine = &cut.displays[0];
    for (at, volume) in [
        (0, 20 * (4000 * 2700 - 900 * 2100)),
        (1, 200 * (4000 * 1000 - 900 * 1000)),
        (2, 200 * (4000 * 1700 - 900 * 1100)),
        (3, 40 * 4000 * 600),
        (4, 40 * (4000 * 2100 - 900 * 2100)),
    ] {
        assert_eq!(
            closed_mesh_six_volume(&part_mesh(fine, at)),
            6 * volume,
            "region {at}"
        );
    }
}

/// A wall no taller than its type's least height (1000 mm from the base and 600 mm from the top:
/// 1600 mm) is refused in the other program's words, as it refuses a wall of 2000 and of 2096 mm
/// whose type's farthest rises add to 2096; a wall a millimetre taller builds, its bands where
/// their rises put them.
pub fn a_wall_no_taller_than_its_types_least_height_is_refused<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    for height in [1500, 1600] {
        let refused =
            construct_model::geometry::Geometry::build(&k, &with_regions(height)).unwrap_err();
        assert_eq!(refused.code, "ShorterThanType");
        assert_eq!(
            refused.message,
            format!(
                "Wall is shorter than minimum height allowed by its type. It is {height} and must be at least 1600."
            )
        );
    }
    let b = built(&k, &with_regions(1601));
    let fine = &b.displays[0];
    let heights: Vec<BTreeSet<i64>> = (0..5).map(|at| used(&part_mesh(fine, at))).collect();
    assert_eq!(
        heights,
        [
            BTreeSet::from([0, 1601]),
            BTreeSet::from([0, 1000]),
            BTreeSet::from([1000, 1601]),
            BTreeSet::from([1001, 1601]),
            BTreeSet::from([0, 1001]),
        ]
    );
}

/// A box seen from above: the least and the most x and y of an outline, in millimetres.
fn plan_box(outline: &[[i64; 2]]) -> [[i64; 2]; 2] {
    let xs = outline.iter().map(|p| p[0]);
    let ys = outline.iter().map(|p| p[1]);
    [
        [xs.clone().min().unwrap(), ys.clone().min().unwrap()],
        [xs.max().unwrap(), ys.max().unwrap()],
    ]
}

/// A corner of two walls 3000 mm high joined band by band (job 28.35, piece A261), as the other
/// program's 2027 joins them (read 12 Dec 2026, construct-standard 02-walls "Regions at a joint"):
/// `S` from (6500, 0) to the corner at the origin, a 20 mm finish (its exterior, to the north) over
/// 200 mm of structure, the structure's lower 1000 mm given to the finish; `W` from (0, 4000) to the
/// corner, 200 mm of another structure, no regions; `S` there first (the lower ID, no arrivals).
///
/// - The plan, band by band, as plain walls of each band's regions joined: below 1000 mm the south
///   wall is finish across its width, so the west wall's structure runs through to the south
///   wall's outer face and the south wall's two finish regions stop at the west wall's face (x 100),
///   as the other program draws it at 500 mm whichever wall was first; above it the two
///   structures butt, S's running through, and the finish still stops at x 100.
/// - The solids, as the other program's: the wall there first runs through whole at every height
///   (S 6600 mm long in each band, W from y 110), whatever its regions.
/// - The quantities by owner: S's finish 20 x 6600 x 3000 plus 200 x 6600 x 1000 mm, its
///   structure 200 x 6600 x 2000 (1.716 and 2.640 m3 there), W 200 x 3890 x 3000 (2.334 m3).
pub fn a_corner_of_a_wall_with_regions_is_joined_band_by_band<E: Engine + Send + 'static>(
    make: impl Fn() -> E,
) {
    let k = kernel(make());
    let finish = ("finish", "plasterboard", 20 * MM);
    let mut south = layered_wall(
        [6500, 0],
        [0, 0],
        3000,
        &[finish, ("structure", "concrete", 200 * MM)],
    );
    let region = |layer: usize, [exterior, interior]: [i64; 2], up: [Value; 2]| json!({ "layer": layer, "exterior": q0(exterior * MM), "interior": q0(interior * MM), "up": up });
    south.args.insert(
        "regions".to_owned(),
        json!([
            region(0, [110, 90], [rise("base", 0), rise("top", 0)]),
            region(0, [90, -110], [rise("base", 0), rise("base", 1000)]),
            region(1, [90, -110], [rise("base", 1000), rise("top", 0)]),
        ]),
    );
    let masonry = [("structure", "masonry", 200 * MM)];
    let west = layered_wall([0, 4000], [0, 0], 3000, &masonry);
    let joined = construct_regen::joins::among(&[("S", &south), ("W", &west)]);
    let (s, w) = (built(&k, &joined[0]), built(&k, &joined[1]));
    let plan = |b: &construct_model::geometry::Built,
                up: Option<[i64; 2]>|
     -> Vec<(String, Vec<[i64; 2]>)> {
        b.displays[0]
            .plan
            .iter()
            .filter(|p| up.is_none() || p.up == up)
            .map(|p| (p.material.clone(), p.outline.clone()))
            .collect()
    };
    let boxes =
        |b: &construct_model::geometry::Built, up: [i64; 2]| -> Vec<(String, [[i64; 2]; 2])> {
            plan(b, Some(up))
                .into_iter()
                .map(|(m, outline)| (m, plan_box(&outline)))
                .collect()
        };
    let named = |m: &str, b: [[i64; 2]; 2]| (m.to_owned(), b);
    assert_eq!(
        boxes(&s, [0, 1000]),
        [
            named("plasterboard", [[100, 90], [6500, 110]]),
            named("plasterboard", [[100, -110], [6500, 90]]),
        ]
    );
    assert_eq!(
        boxes(&w, [0, 1000]),
        [named("masonry", [[-100, -110], [100, 4000]])]
    );
    // Above it the two structures, of different materials, butt with S's (there first) running
    // through to W's outer face, W's stopping on it (y 90), as the other program draws it at
    // 2000 mm (piece A263); the finish still stops at x 100.
    assert_eq!(
        boxes(&s, [1000, 3000]),
        [
            named("plasterboard", [[100, 90], [6500, 110]]),
            named("concrete", [[-100, -110], [6500, 90]]),
        ]
    );
    assert_eq!(
        boxes(&w, [1000, 3000]),
        [named("masonry", [[-100, 90], [100, 4000]])]
    );
    // Each band is joined as plain walls of the regions across it there are.
    for (up, layers) in [
        ([0, 1000], [finish, ("finish", "plasterboard", 200 * MM)]),
        ([1000, 3000], [finish, ("structure", "concrete", 200 * MM)]),
    ] {
        let alike = layered_wall([6500, 0], [0, 0], 3000, &layers);
        let pair = construct_regen::joins::among(&[("S", &alike), ("W", &west)]);
        assert_eq!(
            plan(&s, Some(up)),
            plan(&built(&k, &pair[0]), None),
            "S {up:?}"
        );
        assert_eq!(
            plan(&w, Some(up)),
            plan(&built(&k, &pair[1]), None),
            "W {up:?}"
        );
    }
    band_solids_and_quantities(&s, &w, &joined);
}

/// [`a_corner_of_a_wall_with_regions_is_joined_band_by_band`]'s solids and quantities: each solid
/// stands from its band's bottom to its top, its piece the other program's (S runs through to
/// x -100 in both bands, W from y 110), and the quantities count each band's solids to the layers
/// that own them.
fn band_solids_and_quantities(
    s: &construct_model::geometry::Built,
    w: &construct_model::geometry::Built,
    joined: &[Recipe],
) {
    let parts = |b: &construct_model::geometry::Built| -> Vec<(String, BTreeSet<i64>, i128)> {
        let fine = &b.displays[0];
        (0..fine.parts.len())
            .map(|at| {
                let mesh = part_mesh(fine, at);
                (
                    fine.parts[at].material.clone(),
                    used(&mesh),
                    closed_mesh_six_volume(&mesh) / 6,
                )
            })
            .collect()
    };
    let piece = |m: &str, up: [i64; 2], area: i128| {
        (
            m.to_owned(),
            BTreeSet::from(up),
            area * i128::from(up[1] - up[0]),
        )
    };
    assert_eq!(
        parts(s),
        [
            piece("plasterboard", [0, 1000], 20 * 6600),
            piece("plasterboard", [0, 1000], 200 * 6600),
            piece("plasterboard", [1000, 3000], 20 * 6600),
            piece("concrete", [1000, 3000], 200 * 6600),
        ]
    );
    assert_eq!(
        parts(w),
        [
            piece("masonry", [0, 1000], 200 * 3890),
            piece("masonry", [1000, 3000], 200 * 3890),
        ]
    );
    let volumes = |recipe| -> Vec<construct_params::Volume> {
        let layered = construct_regen::wall_plan::Layered::of(recipe).unwrap();
        let read = construct_regen::wall_measure::quantities(&layered, [0, 0], &[]).unwrap();
        read.layers.iter().map(|l| l.volume).collect()
    };
    let mm3 = construct_params::Volume::from_mm3;
    assert_eq!(
        volumes(&joined[0]),
        [
            mm3(20 * 6600 * 3000 + 200 * 6600 * 1000),
            mm3(200 * 6600 * 2000)
        ]
    );
    assert_eq!(volumes(&joined[1]), [mm3(200 * 3890 * 3000)]);
}
