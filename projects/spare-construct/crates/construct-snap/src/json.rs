//! The page's questions and answers, in JSON, so that the browser's package hands text in and out
//! as construct-regen's `seat_json` does. Every point and length is whole grid steps; an angle is
//! whole angle units (1/9,000,000 of a degree). Reading is strict: a field this does not know is
//! refused, not passed over.
//!
//! - [`kinds_json`]: `{"kinds": [{"id", "name", "keys", "rank", "glyph"}], "reserved_keys": [..],
//!   "increments": {"lengths": [..], "angles": [..]}, "screen_mm": n, "pixels_per_inch": n}`:
//!   what the settings dialog lists and the glyphs drawn, in the order of the kinds' ranks (a
//!   kind's keys `null` when it has none); the keys no kind may take; the default ladders; and how
//!   long on screen an increment may be.
//! - [`find_json`]: `{"items": [item], "pointer": [x, y], "reach": n, "pixel": n, "from": [x, y],
//!   "first": [x, y], "tracks": [track], "paused": [..], "hovered": "element", "turn": n,
//!   "increment": n, "links_off": [..], "kinds": [ids]}` (all but the items, the pointer, the reach
//!   and the kinds optional) gives `{"snaps": [{"kind", "name", "also": [ids], "point": [x, y],
//!   "class": "point" | "along", "items": [..], "tracks": [..], "links": [..], "hovered": bool}]}`,
//!   best first. An item is `{"of": "element" | "grid" | "level" | "reference-plane" | a pack's
//!   own, "shape": {"<shape>": ...}, "element": "id" (optional), "link": {"id", "turn", "by": [x,
//!   y]} (optional)}`, each shape read by its own file under `shapes/` (`{"point": [x, y]}`,
//!   `{"segment": [[x, y], [x, y]]}`, `{"line": {"through", "direction"}}`, `{"arc": {"centre",
//!   "radius", "start", "end", "sweep", "frame"}}`, `{"circle": {"centre", "radius", "frame"}}`); a
//!   track is `{"through": [x, y], "direction": [dx, dy]}` or `{"through": [x, y], "turn": n}`.
//!   [`scene_json`] and [`ask_json`] split the same question in two, so a view's items are read
//!   once and asked many times.
//! - [`increment_json`]: `{"from": [x, y], "before": [x, y], "turn": n, "pointer": [x, y],
//!   "pixel": n, "increments": {"lengths", "angles"}}` (the point drawn from, the one before it,
//!   the view's turn and the ladders optional; a ladder may be empty, that increment off) gives
//!   `{"point": [x, y] | null, "length": n | null, "angle": n | null}`: the increments chosen at
//!   this zoom (`null` when off) and where the pointer goes by them, angles
//!   stepped from the view's x axis and from the last segment (`before` to `from`); the pointer
//!   itself when there is no point to draw from.
//!
//! A question that cannot be answered gives `{"failed": {"code", "message"}}`: the code of the
//! [`SnapError`] (`BadQuestion` for JSON that is not a question).

use crate::find::{Ask, Scene};
use crate::increments::{Increments, PIXELS_PER_INCH, SCREEN_MM, direction};
use crate::item::{Item, Link, Of, Track};
use crate::kind::{Kinds, RESERVED_KEYS, Stroke};
use crate::shape::point;
use crate::shapes::SHAPES;
use crate::{Class, SnapError};
use construct_grids::Point;
use construct_params::{Angle, Length};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

fn steps(at: Point) -> [i64; 2] {
    [at.x.steps(), at.y.steps()]
}

fn refused(error: &SnapError) -> String {
    json!({ "failed": { "code": error.code(), "message": error.to_string() } }).to_string()
}

fn bad(error: &serde_json::Error) -> SnapError {
    SnapError::BadQuestion(error.to_string())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinkJson {
    id: String,
    #[serde(default)]
    turn: i64,
    by: [i64; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemJson {
    of: Of,
    shape: Value,
    #[serde(default)]
    element: Option<String>,
    #[serde(default)]
    link: Option<LinkJson>,
}

impl ItemJson {
    fn item(self) -> Result<Item, SnapError> {
        let Value::Object(map) = self.shape else {
            return Err(SnapError::BadQuestion(
                "a shape is an object with one field, its name".to_owned(),
            ));
        };
        let mut fields = map.into_iter();
        let (Some((name, value)), None) = (fields.next(), fields.next()) else {
            return Err(SnapError::BadQuestion(
                "a shape is an object with one field, its name".to_owned(),
            ));
        };
        let reader = SHAPES
            .iter()
            .find(|reader| reader.name == name)
            .ok_or_else(|| SnapError::BadQuestion(format!("there is no shape called {name:?}")))?;
        let mut item = Item::shared(self.of, (reader.read)(value)?);
        if let Some(element) = self.element {
            item = item.of_element(element);
        }
        if let Some(link) = self.link {
            item = item.in_link(&Link {
                id: link.id,
                turn: Angle::from_units(link.turn),
                by: point(link.by),
            })?;
        }
        Ok(item)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrackJson {
    through: [i64; 2],
    #[serde(default)]
    direction: Option<[i64; 2]>,
    #[serde(default)]
    turn: Option<i64>,
}

impl TrackJson {
    fn track(self) -> Result<Track, SnapError> {
        match (self.direction, self.turn) {
            (Some(direction), None) => Track::new(point(self.through), direction),
            (None, Some(turn)) => Track::at(point(self.through), Angle::from_units(turn)),
            _ => Err(SnapError::BadQuestion(
                "a track has a direction or a turn, not both and not neither".to_owned(),
            )),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AskJson {
    pointer: [i64; 2],
    reach: i64,
    #[serde(default)]
    pixel: Option<i64>,
    #[serde(default)]
    from: Option<[i64; 2]>,
    #[serde(default)]
    first: Option<[i64; 2]>,
    #[serde(default)]
    tracks: Vec<TrackJson>,
    #[serde(default)]
    paused: Vec<usize>,
    #[serde(default)]
    hovered: Option<String>,
    #[serde(default)]
    turn: i64,
    #[serde(default)]
    increment: Option<i64>,
    #[serde(default)]
    links_off: Vec<String>,
    kinds: Vec<String>,
}

impl AskJson {
    fn ask(self) -> Result<Ask, SnapError> {
        let tracks = self
            .tracks
            .into_iter()
            .map(TrackJson::track)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Ask {
            pointer: point(self.pointer),
            reach: Length::from_steps(self.reach),
            pixel: self.pixel.map(Length::from_steps),
            from: self.from.map(point),
            first: self.first.map(point),
            tracks,
            paused: self.paused,
            hovered: self.hovered,
            turn: Angle::from_units(self.turn),
            increment: self.increment.map(Length::from_steps),
            links_off: self.links_off,
            kinds: self.kinds,
        })
    }
}

#[derive(Serialize)]
struct SnapJson<'a> {
    kind: &'a str,
    name: &'a str,
    also: &'a [&'a str],
    point: [i64; 2],
    class: Class,
    items: &'a [usize],
    tracks: &'a [usize],
    links: &'a [String],
    hovered: bool,
}

fn answer(scene: &Scene, ask: &Ask) -> String {
    match scene.find(ask) {
        Ok(snaps) => {
            let snaps: Vec<SnapJson<'_>> = snaps
                .iter()
                .map(|snap| SnapJson {
                    kind: snap.kind,
                    name: snap.name,
                    also: &snap.also,
                    point: steps(snap.point),
                    class: snap.class,
                    items: &snap.items,
                    tracks: &snap.tracks,
                    links: &snap.links,
                    hovered: snap.hovered,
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
    let read: ItemsJson = serde_json::from_str(text).map_err(|e| refused(&bad(&e)))?;
    items(read.items).map_err(|e| refused(&e))
}

fn ask_of(value: Value) -> Result<Ask, SnapError> {
    serde_json::from_value::<AskJson>(value)
        .map_err(|e| bad(&e))?
        .ask()
}

/// The snaps of a scene for a question without its items (the module's header).
#[must_use]
pub fn ask_json(scene: &Scene, text: &str) -> String {
    let asked = serde_json::from_str::<Value>(text)
        .map_err(|e| bad(&e))
        .and_then(ask_of);
    match asked {
        Ok(ask) => answer(scene, &ask),
        Err(error) => refused(&error),
    }
}

/// The snaps for a question with its items (the module's header).
#[must_use]
pub fn find_json(text: &str) -> String {
    let found = serde_json::from_str::<Value>(text)
        .map_err(|e| bad(&e))
        .and_then(|value| {
            let Value::Object(mut fields) = value else {
                return Err(SnapError::BadQuestion("a question is an object".to_owned()));
            };
            let list = fields
                .remove("items")
                .ok_or_else(|| SnapError::BadQuestion("missing field `items`".to_owned()))?;
            let list: Vec<ItemJson> = serde_json::from_value(list).map_err(|e| bad(&e))?;
            let scene = items(list)?;
            Ok((scene, ask_of(Value::Object(fields))?))
        });
    match found {
        Ok((scene, ask)) => answer(&scene, &ask),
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
    keys: Option<&'static str>,
    rank: u16,
    glyph: &'static [Stroke],
}

/// Every kind of snap built in, in the order of their ranks, the keys no kind may take, and the
/// default ladders of increments (the module's header).
#[must_use]
pub fn kinds_json() -> String {
    let kinds: Vec<KindJson> = Kinds::built_in()
        .list()
        .iter()
        .map(|kind| KindJson {
            id: kind.id,
            name: kind.name,
            keys: kind.keys,
            rank: kind.rank,
            glyph: kind.glyph,
        })
        .collect();
    json!({
        "kinds": kinds,
        "reserved_keys": RESERVED_KEYS,
        "increments": LaddersJson::of(&Increments::default()),
        "screen_mm": SCREEN_MM,
        "pixels_per_inch": PIXELS_PER_INCH,
    })
    .to_string()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IncrementJson {
    #[serde(default)]
    from: Option<[i64; 2]>,
    #[serde(default)]
    before: Option<[i64; 2]>,
    #[serde(default)]
    turn: i64,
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
    let mut bases = vec![Angle::from_units(read.turn)];
    if let (Some(before), Some(from)) = (read.before, read.from)
        && let Some(last) = direction(point(before), point(from))?
    {
        bases.push(last);
    }
    let stepped = ladders.step(
        read.from.map(point),
        point(read.pointer),
        Length::from_steps(read.pixel),
        &bases,
    )?;
    Ok(json!({
        "point": stepped.point.map(steps),
        "length": stepped.length.map(Length::steps),
        "angle": stepped.angle.map(Angle::units),
    })
    .to_string())
}

/// The increments at this zoom and where the pointer goes by them (the module's header).
#[must_use]
pub fn increment_json(text: &str) -> String {
    match serde_json::from_str::<IncrementJson>(text) {
        Ok(read) => increment(read).unwrap_or_else(|e| refused(&e)),
        Err(e) => refused(&bad(&e)),
    }
}

#[cfg(test)]
mod tests {
    use super::SHAPES;
    use std::collections::BTreeSet;

    /// The first name two of `names` share, if any.
    fn first_shared<'a>(names: &[&'a str]) -> Option<&'a str> {
        let mut seen = BTreeSet::new();
        names.iter().copied().find(|&name| !seen.insert(name))
    }

    #[test]
    fn no_two_shapes_share_a_name_in_json() {
        // The page names a shape by its reader's name, so two of one name would leave the second
        // unread; the build lists the files, and this sees that each names its own shape.
        let names: Vec<&str> = SHAPES.iter().map(|reader| reader.name).collect();
        assert_eq!(first_shared(&names), None, "{names:?}");
        assert!(names.len() > 1, "{names:?}");
        // Which sees a shared one.
        assert_eq!(first_shared(&["point", "segment", "point"]), Some("point"));
    }
}
