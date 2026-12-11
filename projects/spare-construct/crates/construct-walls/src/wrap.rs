//! Wrapping (job 6.1, CON-A4-F2-P4): which layers of a wall turn the corner at its free ends and
//! at the sides of the doors and windows in it, set by the wall type ([`Wrapping`], stored in its
//! system block from FORMAT.md version 2) with a wall's own choice over it, and where each turned
//! layer lies ([`turned`]). Note CON-A4-F2-P4-wall-wrapping says why.
//!
//! The rule, as the other program does it (read from its 2027 on 12 Dec 2026, 29 walls' cut lines
//! in plan, exported; construct-standard 02-walls). A layer wraps when its own flag says so
//! ([`crate::Layer::wraps`]; only a shell layer may) and the wall wraps on its side there: at a
//! free end (a wall end where no joint is made) on the side [`AtEnds`] names, at an insert's sides
//! on the side or sides [`AtInserts`] names. A wrapping layer turns the corner and runs across
//! the wall from its own inner face:
//!
//! - at a free end, across the core and on across the far side's layers, to the inner face of the
//!   far side's outermost layer whose priority is the same as its own or stronger; where the far
//!   side has none (and for a membrane, which has no priority), to the core's far face. So a
//!   finish 1 (priority 4) turned stops at a far substrate (2) next to the core when the far
//!   finish is a finish 2 (5), and covers that substrate when the far finish is a finish 1;
//! - at an insert, to its family's wall closure plane where it has one (a window's, read as
//!   keeping its distance from the wall's exterior face whatever the wall's thickness), else to
//!   the wall's centre, whichever sides wrap and whatever layers lie between: where both sides
//!   wrap, their turned layers meet there; where one does, the layers beyond it stay flush.
//!
//! Wrapping layers on one side nest: the outermost turns first, and each one inside it turns inside
//! the one before, never running farther than it. Every part of a layer that a turned layer runs
//! across is set back from the end or the opening's edge by that turned layer's thickness, so a
//! layer is set back by the thicknesses of all the turned layers that run across it. Layers on a
//! side that does not wrap, and layers outside a side's wrapping layers, stop flush.
//!
//! [`turned`] gives this as depths across the wall (from its exterior finish face) and setbacks
//! along it (from the end or the opening's edge), both in grid steps, so the plan rule
//! ([`crate::joins`]) and the solid builder (construct-regen's kernel builder, at inserts) lay
//! out the same thing. Exact integers, every step checked; the wall's centre, when the wall is an
//! odd number of steps thick, is the step nearer the exterior. Nothing here is interim.

use serde::{Deserialize, Serialize};

/// Which side's layers wrap at a wall's free ends. The stored names are the variant names in
/// snake case.
#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[serde(rename_all = "snake_case")]
pub enum AtEnds {
    /// No layer wraps: every layer stops flush with the end.
    #[default]
    None,
    /// The exterior shell's wrapping layers turn round the end.
    Exterior,
    /// The interior shell's wrapping layers turn round the end.
    Interior,
}

/// Which side's layers wrap at the sides of an insert (a door or a window). The stored names are
/// the variant names in snake case.
#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
#[serde(rename_all = "snake_case")]
pub enum AtInserts {
    /// No layer wraps: every layer is cut flush with the opening.
    #[default]
    None,
    /// The exterior shell's wrapping layers turn into the opening.
    Exterior,
    /// The interior shell's wrapping layers turn into the opening.
    Interior,
    /// Both shells' wrapping layers turn into the opening, meeting at the wall's centre or the
    /// insert's closure plane.
    Both,
}

impl AtEnds {
    /// Every choice, in its order.
    pub const ALL: [Self; 3] = [Self::None, Self::Exterior, Self::Interior];

    /// Its stored name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Exterior => "exterior",
            Self::Interior => "interior",
        }
    }

    /// The choice a stored name names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.key() == key)
    }

    /// Which sides wrap: exterior, interior.
    #[must_use]
    pub const fn sides(self) -> (bool, bool) {
        match self {
            Self::None => (false, false),
            Self::Exterior => (true, false),
            Self::Interior => (false, true),
        }
    }
}

impl AtInserts {
    /// Every choice, in its order.
    pub const ALL: [Self; 4] = [Self::None, Self::Exterior, Self::Interior, Self::Both];

    /// Its stored name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Exterior => "exterior",
            Self::Interior => "interior",
            Self::Both => "both",
        }
    }

    /// The choice a stored name names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.key() == key)
    }

    /// Which sides wrap: exterior, interior.
    #[must_use]
    pub const fn sides(self) -> (bool, bool) {
        match self {
            Self::None => (false, false),
            Self::Exterior => (true, false),
            Self::Interior => (false, true),
            Self::Both => (true, true),
        }
    }
}

/// A wall type's wrapping: at its free ends and at its inserts. The default wraps nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Wrapping {
    /// At free ends.
    pub ends: AtEnds,
    /// At the sides of inserts.
    pub inserts: AtInserts,
}

impl Wrapping {
    /// Whether it wraps nothing anywhere.
    #[must_use]
    pub fn is_none(self) -> bool {
        self == Self::default()
    }

    /// This wrapping with a wall's own choices over it: each given choice replaces the type's.
    #[must_use]
    pub fn overridden(self, ends: Option<AtEnds>, inserts: Option<AtInserts>) -> Self {
        Self {
            ends: ends.unwrap_or(self.ends),
            inserts: inserts.unwrap_or(self.inserts),
        }
    }
}

/// Where a wall wraps: at a free end, or at the sides of an insert (a door or a window). The two
/// turn their layers to different depths (this module's header).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WrapAt {
    /// A free end: a wall end where no joint is made.
    End,
    /// The sides, head and sill of an insert.
    Insert {
        /// The insert's wall closure plane, where its family has one: its depth from the wall's
        /// exterior finish face, in steps. `None`: the wall's centre.
        closure: Option<i64>,
    },
}

/// One layer as wrapping reads it: its thickness in grid steps (0 or more), whether it wraps, and
/// its priority at a join (1 the strongest; none for a membrane), which sets how far a turned
/// layer runs at a free end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrapLayer {
    /// Its thickness, in steps.
    pub thickness: i64,
    /// Whether it wraps.
    pub wraps: bool,
    /// Its priority at a join: its function's unless it has its own ([`crate::Layer::priority`]).
    pub priority: Option<u8>,
}

/// A part of a layer's depth and how far it is set back there: `from` and `to` are depths from
/// the exterior finish face (`from < to`), `setback` the distance from the end or the opening's
/// edge, all in steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setback {
    /// Where the part begins, from the exterior finish face.
    pub from: i64,
    /// Where it ends.
    pub to: i64,
    /// How far the layer stops short of the end or the opening's edge there.
    pub setback: i64,
}

/// A turned part of a wrapping layer: across the depths `from..to`, between the setbacks `near`
/// (its outer face, toward the end or the opening) and `far`, all in steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    /// The wrapping layer it is part of, by index from the exterior face.
    pub layer: usize,
    /// Where it begins across the wall, from the exterior finish face: on the exterior side the
    /// layer's own inner face, on the interior side where it stops.
    pub from: i64,
    /// Where it ends: on the exterior side where it stops, on the interior side the layer's own
    /// inner face.
    pub to: i64,
    /// Its setback nearer the end or the opening.
    pub near: i64,
    /// Its setback farther in: `near` plus the layer's thickness.
    pub far: i64,
}

/// Where every layer lies at a wrapped end or insert side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turned {
    /// Each layer's setbacks, by index from the exterior face, from the exterior side inward: one
    /// part where it is set back alike across its depth, two where a turn stops inside it (at an
    /// insert, a layer the wall's centre crosses); none for a layer with no thickness.
    pub setbacks: Vec<Vec<Setback>>,
    /// Each turned part, outermost first on the exterior side, then the interior side's.
    pub turns: Vec<Turn>,
}

impl Turned {
    /// Whether anything turns: when nothing does, every setback is 0.
    #[must_use]
    pub fn turns_any(&self) -> bool {
        !self.turns.is_empty()
    }
}

/// The depths of every face from the exterior finish face: `n + 1` of them.
fn depths(layers: &[WrapLayer]) -> Option<Vec<i64>> {
    let mut out = Vec::with_capacity(layers.len().checked_add(1)?);
    let mut depth = 0_i64;
    out.push(depth);
    for layer in layers {
        if layer.thickness < 0 {
            return None;
        }
        depth = depth.checked_add(layer.thickness)?;
        out.push(depth);
    }
    Some(out)
}

/// How deep a layer of `priority` turned at a free end on the `exterior` side (or the interior)
/// runs: to the inner face of the far side's outermost layer whose priority is the same as its own
/// or stronger, covering the far side's layers inside that one; to the core's far face where the
/// far side has none, and for a membrane (which has no priority).
fn end_reach(
    layers: &[WrapLayer],
    faces: &[i64],
    (first, last): (usize, usize),
    exterior: bool,
    priority: Option<u8>,
) -> Option<i64> {
    let core_face = *faces.get(if exterior { last } else { first })?;
    let Some(own) = priority else {
        return Some(core_face);
    };
    let stops = |k: &usize| {
        layers
            .get(*k)
            .and_then(|layer| layer.priority)
            .is_some_and(|theirs| theirs <= own)
    };
    // The far side's outermost layer that stops it: looked for from the face inward.
    let stop = if exterior {
        (last..layers.len()).rev().find(stops)
    } else {
        (0..first).find(stops)
    };
    match stop {
        None => Some(core_face),
        Some(k) if exterior => faces.get(k).copied(),
        Some(k) => faces.get(k.checked_add(1)?).copied(),
    }
}

/// The turned parts of one side's wrapping layers, outermost first, each running to the depth
/// `at` sets (this module's header): an inner one never farther than the one outside it.
fn side(
    layers: &[WrapLayer],
    faces: &[i64],
    core: (usize, usize),
    exterior: bool,
    at: WrapAt,
    turns: &mut Vec<Turn>,
) -> Option<()> {
    let (first, last) = core;
    let total = *faces.last()?;
    let centre = total.div_euclid(2);
    let shell: Vec<usize> = if exterior {
        (0..first).collect()
    } else {
        (last..layers.len()).rev().collect()
    };
    // The setback reached so far, and how deep the turn outside reaches.
    let mut reached = 0_i64;
    let mut outside: Option<i64> = None;
    for k in shell {
        let layer = layers.get(k)?;
        if !layer.wraps || layer.thickness <= 0 {
            continue;
        }
        let inner = *faces.get(if exterior { k.checked_add(1)? } else { k })?;
        let mut reach = match at {
            WrapAt::Insert { closure } => closure.map_or(centre, |depth| depth.clamp(0, total)),
            WrapAt::End => end_reach(layers, faces, core, exterior, layer.priority)?,
        };
        if let Some(limit) = outside {
            reach = if exterior {
                reach.min(limit)
            } else {
                reach.max(limit)
            };
        }
        let (from, to) = if exterior {
            (inner, reach)
        } else {
            (reach, inner)
        };
        if from < to {
            let far = reached.checked_add(layer.thickness)?;
            turns.push(Turn {
                layer: k,
                from,
                to,
                near: reached,
                far,
            });
            reached = far;
            outside = Some(reach);
        }
    }
    Some(())
}

/// Where every layer of a wall lies where it wraps on the sides `exterior` and `interior`, at a
/// free end or at an insert (`at`): the layers from the exterior face, the core the layers
/// `core.0..core.1`. A side wraps only where one of its shell layers wraps; a core layer's flag is
/// never read. Each part of a layer is set back by the thickness of every turned part whose span
/// across the wall holds it. `None` for layers or a core that do not fit (a negative thickness, a
/// core out of range or empty), or a depth beyond an `i64`.
#[must_use]
pub fn turned(
    layers: &[WrapLayer],
    core: (usize, usize),
    exterior: bool,
    interior: bool,
    at: WrapAt,
) -> Option<Turned> {
    let (first, last) = core;
    if first >= last || last > layers.len() {
        return None;
    }
    let faces = depths(layers)?;
    let wraps_in = |range: std::ops::Range<usize>| {
        layers
            .get(range)
            .is_some_and(|shell| shell.iter().any(|l| l.wraps && l.thickness > 0))
    };
    let mut turns = Vec::new();
    if exterior && wraps_in(0..first) {
        side(layers, &faces, core, true, at, &mut turns)?;
    }
    if interior && wraps_in(last..layers.len()) {
        side(layers, &faces, core, false, at, &mut turns)?;
    }
    let mut setbacks: Vec<Vec<Setback>> = vec![Vec::new(); layers.len()];
    for (k, parts) in setbacks.iter_mut().enumerate() {
        let (from, to) = (*faces.get(k)?, *faces.get(k.checked_add(1)?)?);
        if from >= to {
            continue;
        }
        let mut cuts = vec![from, to];
        for turn in &turns {
            cuts.extend(
                [turn.from, turn.to]
                    .into_iter()
                    .filter(|d| from < *d && *d < to),
            );
        }
        cuts.sort_unstable();
        cuts.dedup();
        for pair in cuts.windows(2) {
            let [a, b] = *pair else { return None };
            let mut setback = 0_i64;
            for turn in turns.iter().filter(|t| t.from <= a && b <= t.to) {
                setback = setback.checked_add(turn.far.checked_sub(turn.near)?)?;
            }
            match parts.last_mut() {
                Some(part) if part.setback == setback && part.to == a => part.to = b,
                _ => parts.push(Setback {
                    from: a,
                    to: b,
                    setback,
                }),
            }
        }
    }
    Some(Turned { setbacks, turns })
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, reason = "tests")]
mod tests {
    use super::*;

    /// A layer: thickness, whether it wraps, priority (`0` for a membrane, which has none).
    fn l(thickness: i64, wraps: bool, priority: u8) -> WrapLayer {
        WrapLayer {
            thickness,
            wraps,
            priority: (priority > 0).then_some(priority),
        }
    }

    fn s(from: i64, to: i64, setback: i64) -> Setback {
        Setback { from, to, setback }
    }

    fn t(layer: usize, from: i64, to: i64, near: i64, far: i64) -> Turn {
        Turn {
            layer,
            from,
            to,
            near,
            far,
        }
    }

    // The cases below are the other program's, read from its 2027 on 12 Dec 2026 (a wall's cut
    // lines in plan, exported): finish 1 is priority 4, finish 2 5, a substrate 2, thermal 3,
    // structure 1. Depths are in millimetres from the exterior face.

    /// Its E1: finish 1 (wraps) 20, substrate 15, core 200, substrate 12, finish 2 (wraps) 30,
    /// wrapped on the exterior at a free end: the finish turns across the substrate and the core
    /// to the core's interior face, as the interior side's outermost layer of its priority or
    /// stronger is the substrate next to the core; the substrate and the core stop 20 short, the
    /// interior layers are flush.
    #[test]
    fn at_an_end_a_turned_finish_stops_at_a_far_layer_as_strong_as_it() {
        let layers = [
            l(20, true, 4),
            l(15, false, 2),
            l(200, false, 1),
            l(12, false, 2),
            l(30, true, 5),
        ];
        let e1 = turned(&layers, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(e1.turns, vec![t(0, 20, 235, 0, 20)]);
        assert_eq!(
            e1.setbacks,
            vec![
                vec![s(0, 20, 0)],
                vec![s(20, 35, 20)],
                vec![s(35, 235, 20)],
                vec![s(235, 247, 0)],
                vec![s(247, 277, 0)],
            ]
        );
        // Its E3: the same wall with the exterior substrate wrapping too, wrapped on the
        // interior: finish 2 turns across the interior substrate, the core and the exterior
        // substrate, to finish 1's inner face (every exterior layer is as strong as it or
        // stronger; the outermost is finish 1).
        let mut e3 = layers;
        e3[1].wraps = true;
        let e3 = turned(&e3, (2, 3), false, true, WrapAt::End).unwrap();
        assert_eq!(e3.turns, vec![t(4, 20, 247, 0, 30)]);
        assert_eq!(e3.setbacks[0], vec![s(0, 20, 0)]);
        assert_eq!(e3.setbacks[1], vec![s(20, 35, 30)]);
        assert_eq!(e3.setbacks[3], vec![s(235, 247, 30)]);
        // Its E6: the interior substrate wraps and finish 2 does not; wrapped on the interior,
        // the substrate turns to the core's exterior face (of the exterior layers only the
        // substrate is as strong as it, and it is next to the core); finish 2 is flush.
        let mut e6 = layers;
        e6[3].wraps = true;
        e6[4].wraps = false;
        let e6 = turned(&e6, (2, 3), false, true, WrapAt::End).unwrap();
        assert_eq!(e6.turns, vec![t(3, 35, 235, 0, 12)]);
        assert_eq!(e6.setbacks[4], vec![s(247, 277, 0)]);
        assert_eq!(e6.setbacks[1], vec![s(20, 35, 0)]);
    }

    /// Its S1, S5 and T1 to T6: a turned layer covers the far side's layers up to the outermost
    /// one of its priority or stronger, and stops at that one's inner face.
    #[test]
    fn at_an_end_the_far_layers_inside_the_outermost_as_strong_are_covered() {
        // S1: finish 1 both sides, substrates between: the turned finish covers the interior
        // substrate and stops at the interior finish 1.
        let s1 = [
            l(20, true, 4),
            l(15, false, 2),
            l(200, false, 1),
            l(15, false, 2),
            l(20, true, 4),
        ];
        let got = turned(&s1, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 250, 0, 20)]);
        assert_eq!(got.setbacks[3], vec![s(235, 250, 20)]);
        assert_eq!(got.setbacks[4], vec![s(250, 270, 0)]);
        // T1: interior substrate 15, finish 1 10, finish 2 20 (wraps): to finish 1's inner face.
        let t1 = [
            l(20, true, 4),
            l(15, false, 2),
            l(200, false, 1),
            l(15, false, 2),
            l(10, false, 4),
            l(20, true, 5),
        ];
        let got = turned(&t1, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 250, 0, 20)]);
        // T3: interior substrate, thermal 25, finish 2: finish 1 turned stops at the thermal.
        let t3 = [
            l(20, true, 4),
            l(15, false, 2),
            l(200, false, 1),
            l(15, false, 2),
            l(25, false, 3),
            l(20, true, 5),
        ];
        let got = turned(&t3, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 250, 0, 20)]);
        assert_eq!(got.setbacks[4], vec![s(250, 275, 0)]);
        // T5: finish 2 turned covers every interior layer inside the interior finish 2.
        let t5 = [
            l(20, true, 5),
            l(15, false, 2),
            l(200, false, 1),
            l(15, false, 2),
            l(25, false, 3),
            l(20, true, 5),
        ];
        let got = turned(&t5, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 275, 0, 20)]);
        assert_eq!(got.setbacks[4], vec![s(250, 275, 20)]);
        // T6: thermal 25 (wraps) outside a structure core; interior substrate 15, thermal 10,
        // finish 1 (wraps): the thermal turned covers the substrate, stops at the thermal.
        let t6 = [
            l(25, true, 3),
            l(200, false, 1),
            l(15, false, 2),
            l(10, false, 3),
            l(20, true, 4),
        ];
        let got = turned(&t6, (1, 2), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 25, 240, 0, 25)]);
        // A membrane turned has no priority: it stops at the core's far face.
        let membrane = [l(5, true, 0), l(200, false, 1), l(20, false, 4)];
        let got = turned(&membrane, (1, 2), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 5, 205, 0, 5)]);
    }

    /// Two wrapping layers on one side nest: the outermost turns first and each inner one inside
    /// it, set back by the ones outside it; an inner one runs no farther than the one outside.
    #[test]
    fn wrapping_layers_nest() {
        // Its W-ext2: finish 1 20 and substrate 15 both wrap; core 200; finish 2 30.
        let layers = [
            l(20, true, 4),
            l(15, true, 2),
            l(200, false, 1),
            l(30, true, 5),
        ];
        let got = turned(&layers, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 235, 0, 20), t(1, 35, 235, 20, 35)]);
        assert_eq!(got.setbacks[1], vec![s(20, 35, 20)]);
        assert_eq!(got.setbacks[2], vec![s(35, 235, 35)]);
        assert_eq!(got.setbacks[3], vec![s(235, 265, 0)]);
        // An inner layer stronger-reaching than the one outside it (an order the layers editor
        // refuses) is held to the outer one's depth.
        let odd = [
            l(20, true, 2),
            l(15, true, 5),
            l(200, false, 1),
            l(10, false, 4),
            l(30, false, 5),
        ];
        let got = turned(&odd, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns[1].to, got.turns[0].to);
    }

    /// At an insert every turned layer runs to the wall's centre: its D1 (both sides wrap) meets
    /// there, with the core set back by each side's turns on that side of it; its D2 (exterior
    /// only) stops there and the core beyond it is flush. Its I1, a core off the centre: the
    /// centre is the wall's, not the core's.
    #[test]
    fn at_an_insert_the_turned_layers_run_to_the_wall_s_centre() {
        let layers = [
            l(20, true, 4),
            l(15, false, 2),
            l(200, false, 1),
            l(12, false, 2),
            l(30, true, 5),
        ];
        // 277 thick: its centre, odd, is the step nearer the exterior, 138.
        let both = turned(
            &layers,
            (2, 3),
            true,
            true,
            WrapAt::Insert { closure: None },
        )
        .unwrap();
        assert_eq!(
            both.turns,
            vec![t(0, 20, 138, 0, 20), t(4, 138, 247, 0, 30)]
        );
        assert_eq!(both.setbacks[1], vec![s(20, 35, 20)]);
        assert_eq!(both.setbacks[2], vec![s(35, 138, 20), s(138, 235, 30)]);
        assert_eq!(both.setbacks[3], vec![s(235, 247, 30)]);
        let ext = turned(
            &layers,
            (2, 3),
            true,
            false,
            WrapAt::Insert { closure: None },
        )
        .unwrap();
        assert_eq!(ext.turns, vec![t(0, 20, 138, 0, 20)]);
        assert_eq!(ext.setbacks[2], vec![s(35, 138, 20), s(138, 235, 0)]);
        assert_eq!(ext.setbacks[3], vec![s(235, 247, 0)]);
        // I1: finish 1 20, core 200, finish 2 100: the centre at 160, inside the core 20..220.
        let i1 = [l(20, true, 4), l(200, false, 1), l(100, true, 5)];
        let got = turned(&i1, (1, 2), true, true, WrapAt::Insert { closure: None }).unwrap();
        assert_eq!(
            got.turns,
            vec![t(0, 20, 160, 0, 20), t(2, 160, 220, 0, 100)]
        );
        assert_eq!(got.setbacks[1], vec![s(20, 160, 20), s(160, 220, 100)]);
    }

    /// Its N1, N2 and N4: nested layers turn to their own depths, the inner within the outer; a
    /// membrane on the far side never stops a turn, and one not wrapping on the near side is
    /// crossed.
    #[test]
    fn at_an_end_nested_layers_reach_their_own_depths_and_membranes_stop_nothing() {
        // N1: finish 1 and substrate both wrap; far side substrate, finish 1. The finish covers
        // the far substrate and stops at the far finish; the substrate stops at the core's face.
        let n1 = [
            l(20, true, 4),
            l(15, true, 2),
            l(200, false, 1),
            l(15, false, 2),
            l(20, false, 4),
        ];
        let got = turned(&n1, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 250, 0, 20), t(1, 35, 235, 20, 35)]);
        assert_eq!(got.setbacks[2], vec![s(35, 235, 35)]);
        assert_eq!(got.setbacks[3], vec![s(235, 250, 20)]);
        assert_eq!(got.setbacks[4], vec![s(250, 270, 0)]);
        // N2: far side substrate, membrane, finish 2: the membrane does not stop the finish.
        let n2 = [
            l(20, true, 4),
            l(15, false, 2),
            l(200, false, 1),
            l(15, false, 2),
            l(0, false, 0),
            l(20, false, 5),
        ];
        let got = turned(&n2, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 235, 0, 20)]);
        // N4: a membrane between the finish and the core, not wrapping: the finish still turns.
        let n4 = [
            l(20, true, 4),
            l(0, false, 0),
            l(200, false, 1),
            l(20, false, 5),
        ];
        let got = turned(&n4, (2, 3), true, false, WrapAt::End).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 220, 0, 20)]);
    }

    /// At an insert whose family has a wall closure plane, every turned layer runs to it: its W1
    /// and W2 (one side each, the plane in the core), X3 (across a substrate that does not wrap,
    /// into the core) and W6 (the plane inside a substrate, which is cut there).
    #[test]
    fn at_an_insert_with_a_closure_plane_the_turned_layers_run_to_it() {
        let at = WrapAt::Insert { closure: Some(47) };
        let w1 = [l(20, true, 4), l(200, false, 1), l(100, true, 5)];
        let got = turned(&w1, (1, 2), true, false, at).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 47, 0, 20)]);
        assert_eq!(got.setbacks[1], vec![s(20, 47, 20), s(47, 220, 0)]);
        let got = turned(&w1, (1, 2), false, true, at).unwrap();
        assert_eq!(got.turns, vec![t(2, 47, 220, 0, 100)]);
        assert_eq!(got.setbacks[1], vec![s(20, 47, 0), s(47, 220, 100)]);
        let x3 = [
            l(20, true, 4),
            l(15, false, 2),
            l(200, false, 1),
            l(12, false, 2),
            l(30, true, 5),
        ];
        let got = turned(&x3, (2, 3), true, false, at).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 47, 0, 20)]);
        assert_eq!(got.setbacks[1], vec![s(20, 35, 20)]);
        assert_eq!(got.setbacks[2], vec![s(35, 47, 20), s(47, 235, 0)]);
        let w6 = [
            l(20, true, 4),
            l(40, false, 2),
            l(200, false, 1),
            l(20, true, 5),
        ];
        let got = turned(&w6, (2, 3), true, false, at).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 47, 0, 20)]);
        assert_eq!(got.setbacks[1], vec![s(20, 47, 20), s(47, 60, 0)]);
        assert_eq!(got.setbacks[2], vec![s(60, 260, 0)]);
        // A plane beyond the wall is held to its face.
        let far = WrapAt::Insert {
            closure: Some(1_000),
        };
        let got = turned(&w1, (1, 2), true, false, far).unwrap();
        assert_eq!(got.turns, vec![t(0, 20, 320, 0, 20)]);
    }

    /// Nothing wraps where no shell layer on the side wraps, and a core out of range is refused.
    #[test]
    fn a_side_with_no_wrapping_layer_turns_nothing() {
        let layers = [l(20, false, 4), l(100, false, 1), l(20, false, 4)];
        for at in [WrapAt::End, WrapAt::Insert { closure: None }] {
            let got = turned(&layers, (1, 2), true, true, at).unwrap();
            assert!(!got.turns_any());
            assert!(got.setbacks.iter().flatten().all(|part| part.setback == 0));
            assert!(turned(&layers, (2, 2), true, false, at).is_none());
            assert!(turned(&layers, (1, 4), true, false, at).is_none());
        }
    }
}
