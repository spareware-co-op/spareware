//! The page's questions and answers, in JSON, so that the browser's package hands text in and out
//! as construct-regen's `seat_json` does. Every point and length is whole grid steps; an angle is
//! whole angle units (1/9,000,000 of a degree). Reading is strict: a field this does not know is
//! refused, not passed over.
//!
//! - [`kinds_json`]: `{"kinds": [{"id", "name", "keys", "glyph"}], "increments": {"lengths": [..],
//!   "angles": [..]}, "min_pixels": n}`: what the settings dialog lists and the glyphs drawn; the
//!   default ladders.
//! - [`find_json`]: `{"items": [{"of": "element" | "grid" | "level" | "reference-plane", "shape":
//!   {"point": [x, y]} | {"segment": [[x, y], [x, y]]} | {"arc": {"centre", "radius", "start",
//!   "end"}} | {"circle": {"centre", "radius"}}}], "pointer": [x, y], "reach": n, "from": [x, y]
//!   (optional), "tracks": [{"through": [x, y], "direction": [dx, dy]}] (optional), "kinds":
//!   [ids]}` gives `{"snaps": [{"kind", "name", "point": [x, y], "class": "point" | "along",
//!   "items": [..], "tracks": [..]}]}`, best first. [`scene_json`] and [`ask_json`] split the same
//!   question in two, so a view's items are read once and asked many times.
//! - [`increment_json`]: `{"from": [x, y] (optional), "pointer": [x, y], "pixel": n, "increments":
//!   {"lengths", "angles"} (optional)}` gives `{"point": [x, y] | null, "length": n, "angle": n}`:
//!   the increments chosen at this zoom and where the pointer goes by them (on the grid of the
//!   length increment when there is no point to draw from).
//!
//! A question that cannot be answered gives `{"failed": {"code", "message"}}`: the code of the
//! [`SnapError`], or `BadQuestion` for JSON that is not a question.

use crate::find::{Ask, Scene};
use crate::increments::{Increments, MIN_PIXELS};
use crate::item::{Item, Of, Shape, Track};
use crate::kind::Stroke;
use crate::kinds::KINDS;
use crate::{Class, SnapError};
use construct_grids::Point;
use construct_params::{Angle, Length};
use serde::{Deserialize, Serialize};
use serde_json::json;

fn point(at: [i64; 2]) -> Point {
    let [x, y] = at;
    Point::new(Length::from_steps(x), Length::from_steps(y))
}

fn steps(at: Point) -> [i64; 2] {
    [at.x.steps(), at.y.steps()]
}

fn failed(code: &str, message: &str) -> String {
    json!({ "failed": { "code": code, "message": message } }).to_string()
}

fn refused(error: &SnapError) -> String {
    failed(error.code(), &error.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "lowercase")]
enum ShapeJson {
    Point([i64; 2]),
    Segment([[i64; 2]; 2]),
    Arc {
        centre: [i64; 2],
        radius: i64,
        start: [i64; 2],
        end: [i64; 2],
    },
    Circle {
        centre: [i64; 2],
        radius: i64,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemJson {
    of: Of,
    shape: ShapeJson,
}

impl ItemJson {
    fn item(self) -> Result<Item, SnapError> {
        let shape = match self.shape {
            ShapeJson::Point(at) => Shape::Point(point(at)),
            ShapeJson::Segment([from, to]) => Shape::Segment {
                from: point(from),
                to: point(to),
            },
            ShapeJson::Arc {
                centre,
                radius,
                start,
                end,
            } => Shape::Arc {
                centre: point(centre),
                radius: Length::from_steps(radius),
                start: point(start),
                end: point(end),
            },
            ShapeJson::Circle { centre, radius } => Shape::Circle {
                centre: point(centre),
                radius: Length::from_steps(radius),
            },
        };
        Item::new(self.of, shape)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackJson {
    through: [i64; 2],
    direction: [i64; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskJson {
    pointer: [i64; 2],
    reach: i64,
    #[serde(default)]
    from: Option<[i64; 2]>,
    #[serde(default)]
    tracks: Vec<TrackJson>,
    kinds: Vec<String>,
}

impl AskJson {
    fn ask(self) -> Result<Ask, SnapError> {
        let tracks = self
            .tracks
            .into_iter()
            .map(|track| Track::new(point(track.through), track.direction))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Ask {
            pointer: point(self.pointer),
            reach: Length::from_steps(self.reach),
            from: self.from.map(point),
            tracks,
            kinds: self.kinds,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FindJson {
    items: Vec<ItemJson>,
    pointer: [i64; 2],
    reach: i64,
    #[serde(default)]
    from: Option<[i64; 2]>,
    #[serde(default)]
    tracks: Vec<TrackJson>,
    kinds: Vec<String>,
}

#[derive(Serialize)]
struct SnapJson<'a> {
    kind: &'a str,
    name: &'a str,
    point: [i64; 2],
    class: Class,
    items: &'a [usize],
    tracks: &'a [usize],
}

fn answer(scene: &Scene, ask: &Ask) -> String {
    match scene.find(ask) {
        Ok(snaps) => {
            let snaps: Vec<SnapJson<'_>> = snaps
                .iter()
                .map(|snap| SnapJson {
                    kind: snap.kind,
                    name: snap.name,
                    point: steps(snap.point),
                    class: snap.class,
                    items: &snap.items,
                    tracks: &snap.tracks,
                })
                .collect();
            json!({ "snaps": snaps }).to_string()
        }
        Err(error) => refused(&error),
    }
}

fn items(list: Vec<ItemJson>) -> Result<Scene, SnapError> {
    let items = list
        .into_iter()
        .map(ItemJson::item)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Scene::new(items))
}

/// A view's items read from `{"items": [...]}` (the module's header), to be asked many times with
/// [`ask_json`]; a refusal is the answer to give the page instead.
///
/// # Errors
///
/// The JSON of a refusal: `BadQuestion`, or the code of the item's [`SnapError`].
pub fn scene_json(text: &str) -> Result<Scene, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ItemsJson {
        items: Vec<ItemJson>,
    }
    let read: ItemsJson =
        serde_json::from_str(text).map_err(|e| failed("BadQuestion", &e.to_string()))?;
    items(read.items).map_err(|e| refused(&e))
}

/// The snaps of a scene for a question without its items (the module's header).
#[must_use]
pub fn ask_json(scene: &Scene, text: &str) -> String {
    let read: AskJson = match serde_json::from_str(text) {
        Ok(read) => read,
        Err(e) => return failed("BadQuestion", &e.to_string()),
    };
    match read.ask() {
        Ok(ask) => answer(scene, &ask),
        Err(error) => refused(&error),
    }
}

/// The snaps for a question with its items (the module's header).
#[must_use]
pub fn find_json(text: &str) -> String {
    let read: FindJson = match serde_json::from_str(text) {
        Ok(read) => read,
        Err(e) => return failed("BadQuestion", &e.to_string()),
    };
    let scene = match items(read.items) {
        Ok(scene) => scene,
        Err(error) => return refused(&error),
    };
    let ask = AskJson {
        pointer: read.pointer,
        reach: read.reach,
        from: read.from,
        tracks: read.tracks,
        kinds: read.kinds,
    };
    match ask.ask() {
        Ok(ask) => answer(&scene, &ask),
        Err(error) => refused(&error),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaddersJson {
    lengths: Vec<i64>,
    angles: Vec<i64>,
}

impl LaddersJson {
    fn of(increments: &Increments) -> Self {
        Self {
            lengths: increments.lengths().iter().map(|l| l.steps()).collect(),
            angles: increments.angles().iter().map(|a| a.units()).collect(),
        }
    }

    fn increments(self) -> Result<Increments, SnapError> {
        Increments::new(
            self.lengths.into_iter().map(Length::from_steps).collect(),
            self.angles.into_iter().map(Angle::from_units).collect(),
        )
    }
}

#[derive(Serialize)]
struct KindJson {
    id: &'static str,
    name: &'static str,
    keys: &'static str,
    glyph: &'static [Stroke],
}

/// Every kind of snap and the default ladders of increments (the module's header).
#[must_use]
pub fn kinds_json() -> String {
    let kinds: Vec<KindJson> = KINDS
        .iter()
        .map(|kind| KindJson {
            id: kind.id,
            name: kind.name,
            keys: kind.keys,
            glyph: kind.glyph,
        })
        .collect();
    json!({
        "kinds": kinds,
        "increments": LaddersJson::of(&Increments::default()),
        "min_pixels": MIN_PIXELS,
    })
    .to_string()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IncrementJson {
    #[serde(default)]
    from: Option<[i64; 2]>,
    pointer: [i64; 2],
    pixel: i64,
    #[serde(default)]
    increments: Option<LaddersJson>,
}

fn increment(read: IncrementJson) -> Result<String, SnapError> {
    let ladders = match read.increments {
        Some(ladders) => ladders.increments()?,
        None => Increments::default(),
    };
    let stepped = ladders.step(
        read.from.map(point),
        point(read.pointer),
        Length::from_steps(read.pixel),
    )?;
    Ok(json!({
        "point": stepped.point.map(steps),
        "length": stepped.length.steps(),
        "angle": stepped.angle.units(),
    })
    .to_string())
}

/// The increments at this zoom and where the pointer goes by them (the module's header).
#[must_use]
pub fn increment_json(text: &str) -> String {
    match serde_json::from_str::<IncrementJson>(text) {
        Ok(read) => increment(read).unwrap_or_else(|e| refused(&e)),
        Err(e) => failed("BadQuestion", &e.to_string()),
    }
}
