//! A joint among walls whose type's layers change up their height (job 28.35, piece A261;
//! construct-standard 02-walls "Regions at a joint", read from the other program's 2027 on 12 Dec
//! 2026), made band by band: between two heights where no region of the walls at the joint begins
//! or ends, each wall is read as a plain layered wall of the regions across it there, each with its
//! owner layer's function, priority and material, and the rule ([`super::join`]) joins them as it
//! joins any walls. So where a type gives the lower part of its structure to its finish, a plain
//! structure wall it meets runs through below that height, and the two structures meet above it,
//! as in the other program.
//!
//! - [`PlanRegion`]: a region as the rule reads it, a layer with its own bottom and top.
//! - [`PlanWall::at_height`]: a wall as it stands at a height inside a band.
//! - [`band_edges`]: the heights a wall's joints change at, among the walls given.
//!
//! Pure and exact: heights are compared, never worked out. Depends on this module's [`PlanWall`]
//! and [`PlanLayer`] and construct-params (`Length`). Nothing here is interim.

use std::collections::BTreeSet;

use construct_params::Length;

use super::{PlanLayer, PlanWall};

/// A region of a wall whose type's layers change up its height, as the rule reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRegion {
    /// It as a layer: its owner's function, priority and material, its own two faces.
    pub layer: PlanLayer,
    /// Its place among the wall's regions, as the wall's builder lists them.
    pub slot: usize,
    /// The height of its bottom, in the model.
    pub low: Length,
    /// The height of its top, in the model.
    pub high: Length,
}

impl PlanWall {
    /// The wall as it stands at the height `z` in the model, and what each of its layers there is:
    /// a wall with regions as the regions across it at `z` (each from its own bottom up to, not
    /// including, its own top), from its exterior face, each with its region's [`PlanRegion::slot`];
    /// a wall without, itself, each layer with its own index. Asked at a height strictly inside a
    /// band of [`band_edges`], the regions across it are the same over the whole band.
    #[must_use]
    pub fn at_height(&self, z: Length) -> (PlanWall, Vec<usize>) {
        if self.regions.is_empty() {
            return (self.clone(), (0..self.layers.len()).collect());
        }
        let mut here: Vec<&PlanRegion> = self
            .regions
            .iter()
            .filter(|r| r.low <= z && z < r.high)
            .collect();
        // From the exterior face: offsets are positive toward the exterior.
        here.sort_by_key(|r| std::cmp::Reverse(r.layer.exterior));
        let mut wall = self.clone();
        wall.layers = here.iter().map(|r| r.layer.clone()).collect();
        // Every region across it stands in for its core: a type whose layers change up its height
        // wraps nothing (construct-regen refuses it), so nothing turns.
        wall.core = [0, wall.layers.len()];
        wall.regions = Vec::new();
        (wall, here.iter().map(|r| r.slot).collect())
    }
}

/// The heights, in the model, at which the joints of `me` among `walls` change: its base, its top
/// and, between them, every height at which a region of any of `walls` begins or ends, in order and
/// each once. A band lies between each two.
#[must_use]
pub fn band_edges(walls: &[PlanWall], me: &PlanWall) -> Vec<Length> {
    let mut edges = BTreeSet::from([me.base, me.top]);
    for region in walls.iter().flat_map(|w| &w.regions) {
        for z in [region.low, region.high] {
            if me.base < z && z < me.top {
                edges.insert(z);
            }
        }
    }
    edges.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Function;

    fn layer(function: Function, exterior: i32, interior: i32) -> PlanLayer {
        PlanLayer {
            function,
            priority: function.priority(),
            material: "m".to_owned(),
            exterior: Length::from_mm(exterior),
            interior: Length::from_mm(interior),
            wraps: false,
        }
    }

    fn region(slot: usize, function: Function, faces: [i32; 2], up: [i32; 2]) -> PlanRegion {
        PlanRegion {
            layer: layer(function, faces[0], faces[1]),
            slot,
            low: Length::from_mm(up[0]),
            high: Length::from_mm(up[1]),
        }
    }

    /// A finish 20 over structure 200, the structure's lower 1000 given to the finish, 3000 high:
    /// at 500 it is the finish's two regions from the exterior, at 2000 the finish and the upper
    /// structure, each with its region's slot; a region's own top is not in it. A wall with no
    /// regions is itself at any height.
    #[test]
    fn a_wall_stands_as_the_regions_across_it_at_a_height() {
        let mut wall = PlanWall::new(
            "S".to_owned(),
            (
                [Length::from_mm(0), Length::from_mm(0)],
                [Length::from_mm(6500), Length::from_mm(0)],
            ),
            (Length::from_mm(0), Length::from_mm(3000)),
            vec![
                layer(Function::Finish, 110, 90),
                layer(Function::Structure, 90, -110),
            ],
            [1, 2],
        );
        wall.regions = vec![
            region(0, Function::Finish, [110, 90], [0, 3000]),
            region(1, Function::Finish, [90, -110], [0, 1000]),
            region(2, Function::Structure, [90, -110], [1000, 3000]),
        ];
        let (low, slots) = wall.at_height(Length::from_mm(500));
        assert_eq!(slots, [0, 1]);
        assert_eq!(
            low.layers,
            [
                layer(Function::Finish, 110, 90),
                layer(Function::Finish, 90, -110)
            ]
        );
        assert_eq!((low.core, low.regions.len()), ([0, 2], 0));
        let (high, slots) = wall.at_height(Length::from_mm(1000));
        assert_eq!(slots, [0, 2]);
        assert_eq!(high.layers[1], layer(Function::Structure, 90, -110));
        // Listed the other way round, the regions still come from the exterior face.
        wall.regions.reverse();
        assert_eq!(wall.at_height(Length::from_mm(2000)).1, [0, 2]);

        let mut plain = wall.clone();
        plain.regions = Vec::new();
        let (same, slots) = plain.at_height(Length::from_mm(500));
        assert_eq!((same, slots), (plain.clone(), vec![0, 1]));

        // Its band edges among itself and a plain wall: its base, the 1000 split, its top; a
        // region edge at or outside its own base and top is not one.
        assert_eq!(
            band_edges(&[wall.clone(), plain.clone()], &plain),
            [0, 1000, 3000].map(Length::from_mm)
        );
        let mut short = plain;
        short.top = Length::from_mm(1000);
        assert_eq!(
            band_edges(&[wall, short.clone()], &short),
            [0, 1000].map(Length::from_mm)
        );
    }
}
