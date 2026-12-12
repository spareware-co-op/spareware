//! A wall's own choices for its joins and its wrapping (job 6.1, CON-A4-F2-P2 and P4), as its
//! record keeps them: whether joins are allowed at each of its ends, how each of its joints is
//! made, and its wrapping switched off at either end. Pure data in one stored spelling each; the join
//! rule ([`crate::joins`]) reads them, construct-api's wall commands write them, and
//! construct-model's FORMAT.md ("Walls") says where they sit in the record (the layered wall's
//! recipe arguments [`JOINING`] and [`WRAPPING`]).
//!
//! - [`Joining`]: [`Joining::allowed`] at the start and at the end (both by default), and a
//!   [`Choice`] for each joint by the other wall's ID ([`Joining::with`]). A joint is two walls'
//!   and is kept once, by the wall whose ID is the lower of the two ([`keeper`]), so the two can
//!   never disagree; a choice naming a wall that no longer meets this one is not read.
//! - [`Choice`]: the joint's [`JoinKind`] (butt, mitre or square-off) and, for a butt or a
//!   square-off, which wall runs through ([`Choice::first`]).
//! - [`JoinDisplay`]: whether a view's plan cleans a joint or draws the joint line there
//!   ([`Joining::display`], by the view), kept by the same wall as the joint's choice, apart from
//!   it.
//! - [`OwnWrap`]: whether the wall's wrapping is switched off at each of its ends (the other
//!   program's control by each end); its type's Wrapping at Ends still says which side wraps.
//!
//! Promises: [`Joining::to_json`] and [`OwnWrap::to_json`] write one spelling (keys sorted, as
//! `serde_json` writes a map), nothing for the defaults, and the readers refuse anything else.
//! Nothing here is interim.

use crate::error::WallError;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;

/// The layered wall's recipe argument that keeps its [`Joining`]; absent when it is the default.
pub const JOINING: &str = "joining";
/// The layered wall's recipe argument that keeps its [`OwnWrap`]; absent when it has none.
pub const WRAPPING: &str = "wrapping";

/// How a joint is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JoinKind {
    /// One wall's layers run through and the other's stop against them: where two layers of the
    /// same priority meet, the first wall's runs through. Every joint may be a butt; a T and a
    /// cross are only ever one.
    Butt,
    /// At a corner, layers of the same priority meet on the line from where their outer faces
    /// cross to where their inner faces cross: the default at a corner.
    Mitre,
    /// At a corner, a butt whose through wall ends square to its own line, past the corner's
    /// outer point, where every one of its layers runs through: at a right angle the same as a
    /// butt.
    SquareOff,
}

impl JoinKind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::Butt, Self::Mitre, Self::SquareOff];

    /// Its stored name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Butt => "butt",
            Self::Mitre => "mitre",
            Self::SquareOff => "square-off",
        }
    }

    /// The kind a stored name names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

/// How one joint is made, as a person chose it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// Its kind.
    pub kind: JoinKind,
    /// The wall that runs through, by ID: for a butt or a square-off at a corner, the one whose
    /// layers win where two of the same priority meet; at a cross, the one that is not cut, where
    /// both could be. `None` for a mitre, and read as the wall of the lower ID where it is wanted.
    pub first: Option<String>,
}

/// How one view's plan draws one joint, as a person chose it there with the Wall Joins tool (job
/// 28.36, piece A215; the other program's Display: Use view setting, Clean join, Don't clean join,
/// kept per joint and per view, read in its 2027 on 13 Dec 2026: a new plan of the same level drew
/// the joint clean). The view's setting, which no joint keeps, cleans every joint today (job 27.30
/// adds a view's own choice).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JoinDisplay {
    /// Cleaned: no line between the two walls, nor between their layers of one function and
    /// material.
    Clean,
    /// Not cleaned: the joint line drawn, each wall's edges along the other drawn on across it.
    DontClean,
}

impl JoinDisplay {
    /// Both, in order.
    pub const ALL: [Self; 2] = [Self::Clean, Self::DontClean];

    /// Its stored name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::DontClean => "dont-clean",
        }
    }

    /// The display a stored name names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|display| display.key() == key)
    }
}

/// One of a wall's two ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum WallEnd {
    /// Its start.
    Start,
    /// Its end.
    End,
}

impl WallEnd {
    /// Both, in order.
    pub const BOTH: [Self; 2] = [Self::Start, Self::End];

    /// Its stored name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::End => "end",
        }
    }

    /// The end a stored name names.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::BOTH.into_iter().find(|end| end.key() == key)
    }

    /// Its place in a pair: 0 for the start, 1 for the end.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Start => 0,
            Self::End => 1,
        }
    }
}

/// A wall's own join choices. The default allows joins at both ends and chooses nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joining {
    /// Whether joins are allowed at its start and at its end.
    pub allowed: [bool; 2],
    /// Its choice for each joint it keeps, by the other wall's ID.
    pub with: BTreeMap<String, Choice>,
    /// When each of its ends, start first, last came to where it is on its own (job 28.1, piece
    /// A259): the number of the log entry that drew it or moved that end there, not carried along
    /// by a wall it was joined to; 0 for an end from before these were kept. At a corner with no
    /// choice of the two walls', the wall whose end was there first runs through, as the other
    /// program's does (read in its 2027, 12 Dec 2026: a wall drawn or moved to another's end butts
    /// it, the other's layers running through). Written by construct-api's commands alone.
    pub arrived: [u64; 2],
    /// How each view draws each joint it keeps, by the other wall's ID and then the view's, where
    /// a person chose one there (job 28.36, piece A215); a joint and view not listed take the view's
    /// setting. Kept by the keeper of the two ([`keeper`]), as [`Joining::with`] is, and apart from
    /// it: a display can be chosen at a T or a cross, where there is no kind to choose.
    pub display: BTreeMap<String, BTreeMap<String, JoinDisplay>>,
}

impl Default for Joining {
    fn default() -> Self {
        Self {
            allowed: [true, true],
            with: BTreeMap::new(),
            arrived: [0, 0],
            display: BTreeMap::new(),
        }
    }
}

/// Which of two walls keeps their joint's choice: the one whose ID is the lower.
#[must_use]
pub fn keeper<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a <= b { a } else { b }
}

fn malformed(what: &str, why: &str) -> WallError {
    WallError::Malformed(format!("{what}: {why}"))
}

impl Joining {
    /// Whether it is the default: nothing to keep.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether joins are allowed at `end`.
    #[must_use]
    pub fn allows(&self, end: WallEnd) -> bool {
        self.allowed.get(end.index()).copied().unwrap_or(true)
    }

    /// Its stored form: `{"arrived":[s,e],"disallow":[...],"display":{...},"with":{...}}`, each
    /// part only when it holds something (`arrived` [`Joining::arrived`], when either end's is not
    /// 0; `disallow` the ends where joins are not allowed, start first; `display` each joint's
    /// [`JoinDisplay`] by the other wall's ID and the view's, `{"<wall>":{"<view>":<display>}}`;
    /// `with` each choice by the other wall's ID,
    /// `{"first":<ID>,"kind":<kind>}` with `first` only when it names one). `None` for the
    /// default.
    #[must_use]
    pub fn to_json(&self) -> Option<Json> {
        let mut out = Map::new();
        if self.arrived != [0, 0] {
            out.insert("arrived".to_owned(), json!(self.arrived));
        }
        if !self.display.is_empty() {
            let shown: Map<String, Json> = self
                .display
                .iter()
                .map(|(other, views)| {
                    let views: Map<String, Json> = views
                        .iter()
                        .map(|(view, display)| (view.clone(), json!(display.key())))
                        .collect();
                    (other.clone(), Json::Object(views))
                })
                .collect();
            out.insert("display".to_owned(), Json::Object(shown));
        }
        let disallowed: Vec<&str> = WallEnd::BOTH
            .into_iter()
            .filter(|&end| !self.allows(end))
            .map(WallEnd::key)
            .collect();
        if !disallowed.is_empty() {
            out.insert("disallow".to_owned(), json!(disallowed));
        }
        if !self.with.is_empty() {
            let mut with = Map::new();
            for (other, choice) in &self.with {
                let mut row = Map::new();
                if let Some(first) = &choice.first {
                    row.insert("first".to_owned(), json!(first));
                }
                row.insert("kind".to_owned(), json!(choice.kind.key()));
                with.insert(other.clone(), Json::Object(row));
            }
            out.insert("with".to_owned(), Json::Object(with));
        }
        (!out.is_empty()).then_some(Json::Object(out))
    }

    /// Reads [`Joining::to_json`]'s form; absent is the default.
    ///
    /// # Errors
    /// [`WallError::Malformed`] for anything that form would not be.
    pub fn from_json(value: Option<&Json>) -> Result<Self, WallError> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let what = "a wall's joining";
        let object = value
            .as_object()
            .ok_or_else(|| malformed(what, "it is not an object"))?;
        let mut out = Self::default();
        for (key, part) in object {
            match key.as_str() {
                "arrived" => {
                    let ends = part
                        .as_array()
                        .filter(|ends| ends.len() == 2)
                        .ok_or_else(|| malformed(what, "arrived is not a list of two"))?;
                    for (slot, end) in out.arrived.iter_mut().zip(ends) {
                        *slot = end
                            .as_u64()
                            .ok_or_else(|| malformed(what, "arrived holds a number it cannot"))?;
                    }
                }
                "disallow" => {
                    let ends = part
                        .as_array()
                        .ok_or_else(|| malformed(what, "disallow is not a list"))?;
                    for end in ends {
                        let end = end
                            .as_str()
                            .and_then(WallEnd::from_key)
                            .ok_or_else(|| malformed(what, "disallow names an end it has not"))?;
                        if let Some(slot) = out.allowed.get_mut(end.index()) {
                            *slot = false;
                        }
                    }
                }
                "display" => {
                    let rows = part
                        .as_object()
                        .ok_or_else(|| malformed(what, "display is not an object"))?;
                    for (other, views) in rows {
                        let views = views
                            .as_object()
                            .ok_or_else(|| malformed(what, "a joint's displays are not by view"))?;
                        let mut kept = BTreeMap::new();
                        for (view, shown) in views {
                            let display = shown
                                .as_str()
                                .and_then(JoinDisplay::from_key)
                                .ok_or_else(|| malformed(what, "a display is not one it knows"))?;
                            kept.insert(view.clone(), display);
                        }
                        if kept.is_empty() {
                            return Err(malformed(what, "a joint's displays name no view"));
                        }
                        out.display.insert(other.clone(), kept);
                    }
                }
                "with" => {
                    let rows = part
                        .as_object()
                        .ok_or_else(|| malformed(what, "with is not an object"))?;
                    for (other, row) in rows {
                        out.with.insert(other.clone(), choice(row, what)?);
                    }
                }
                other => return Err(malformed(what, &format!("{other} is not one of its parts"))),
            }
        }
        if out.to_json().as_ref() != Some(value) {
            return Err(malformed(what, "it is not in its one spelling"));
        }
        Ok(out)
    }

    /// The choice for the joint of walls `me` and `other` among `walls` (each wall's ID and
    /// joining): the one the keeper of the two holds ([`keeper`]).
    #[must_use]
    pub fn choice_of<'a>(
        me: (&'a str, &'a Joining),
        other: (&'a str, &'a Joining),
    ) -> Option<&'a Choice> {
        let ((a, ja), (b, jb)) = (me, other);
        if keeper(a, b) == a {
            ja.with.get(b)
        } else {
            jb.with.get(a)
        }
    }

    /// How each view draws the joint of walls `me` and `other` (each wall's ID and joining), by
    /// the view's ID: the displays the keeper of the two holds ([`keeper`]); a view not listed takes
    /// its own setting.
    #[must_use]
    pub fn displays_of<'a>(
        me: (&'a str, &'a Joining),
        other: (&'a str, &'a Joining),
    ) -> Option<&'a BTreeMap<String, JoinDisplay>> {
        let ((a, ja), (b, jb)) = (me, other);
        if keeper(a, b) == a {
            ja.display.get(b)
        } else {
            jb.display.get(a)
        }
    }

    /// Whether some view draws the joint of walls `me` and `other` not cleaned.
    #[must_use]
    pub fn drawn_uncleaned(me: (&str, &Joining), other: (&str, &Joining)) -> bool {
        Self::displays_of(me, other)
            .is_some_and(|views| views.values().any(|&d| d == JoinDisplay::DontClean))
    }
}

fn choice(row: &Json, what: &str) -> Result<Choice, WallError> {
    let row = row
        .as_object()
        .ok_or_else(|| malformed(what, "a choice is not an object"))?;
    let kind = row
        .get("kind")
        .and_then(Json::as_str)
        .and_then(JoinKind::from_key)
        .ok_or_else(|| malformed(what, "a choice has no kind it knows"))?;
    let first = match row.get("first") {
        None => None,
        Some(Json::String(first)) => Some(first.clone()),
        Some(_) => return Err(malformed(what, "a choice's first is not an ID")),
    };
    if row.keys().any(|key| key != "kind" && key != "first") {
        return Err(malformed(what, "a choice has a part it does not know"));
    }
    Ok(Choice { kind, first })
}

/// A wall's own wrapping: whether it is switched off at its start and at its end, the other
/// program's control by each end of a chosen wall (read from its 2027 on 12 Dec 2026). An end
/// switched off ends square whatever its type's Wrapping at Ends says; an end not switched off
/// wraps as the type says. It is kept whatever the type says, so it holds through a change of
/// the wall's type or of the type's wrapping, as the other program's does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnWrap {
    /// Switched off at its start and at its end, by [`WallEnd::index`].
    pub off: [bool; 2],
}

impl OwnWrap {
    /// Whether its wrapping is switched off at `end`.
    #[must_use]
    pub fn is_off(&self, end: WallEnd) -> bool {
        self.off.get(end.index()).copied().unwrap_or(false)
    }

    /// Its stored form, `{"off":[<end>...]}` naming each end switched off, start first; `None`
    /// when neither is.
    #[must_use]
    pub fn to_json(&self) -> Option<Json> {
        let off: Vec<&str> = WallEnd::BOTH
            .into_iter()
            .filter(|&end| self.is_off(end))
            .map(WallEnd::key)
            .collect();
        (!off.is_empty()).then(|| json!({ "off": off }))
    }

    /// Reads [`OwnWrap::to_json`]'s form; absent is neither end switched off.
    ///
    /// # Errors
    /// [`WallError::Malformed`] for anything that form would not be.
    pub fn from_json(value: Option<&Json>) -> Result<Self, WallError> {
        let Some(value) = value else {
            return Ok(Self::default());
        };
        let what = "a wall's own wrapping";
        let listed = value
            .get("off")
            .and_then(Json::as_array)
            .ok_or_else(|| malformed(what, "off is not a list"))?;
        let mut out = Self::default();
        for key in listed {
            let end = key
                .as_str()
                .and_then(WallEnd::from_key)
                .ok_or_else(|| malformed(what, "off names an end it has not"))?;
            if let Some(slot) = out.off.get_mut(end.index()) {
                *slot = true;
            }
        }
        if out.to_json().as_ref() != Some(value) {
            return Err(malformed(what, "it is not in its one spelling"));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each form writes one spelling and reads back; the defaults write nothing; anything else is
    /// refused.
    #[test]
    fn choices_read_back_in_one_spelling() {
        let mut joining = Joining::default();
        assert_eq!(joining.to_json(), None);
        assert_eq!(Joining::from_json(None).unwrap(), joining);
        joining.allowed = [false, true];
        joining.with.insert(
            "w2".to_owned(),
            Choice {
                kind: JoinKind::Butt,
                first: Some("w2".to_owned()),
            },
        );
        joining.with.insert(
            "w3".to_owned(),
            Choice {
                kind: JoinKind::Mitre,
                first: None,
            },
        );
        let text = joining.to_json().unwrap();
        assert_eq!(
            text.to_string(),
            r#"{"disallow":["start"],"with":{"w2":{"first":"w2","kind":"butt"},"w3":{"kind":"mitre"}}}"#
        );
        assert_eq!(Joining::from_json(Some(&text)).unwrap(), joining);
        for bad in [
            json!({}),
            json!({"disallow": []}),
            json!({"disallow": ["middle"]}),
            json!({"with": {"w2": {"kind": "glued"}}}),
            json!({"with": {"w2": {"kind": "butt", "glue": 1}}}),
            json!({"order": 1}),
        ] {
            assert!(Joining::from_json(Some(&bad)).is_err(), "{bad}");
        }
        let own = OwnWrap { off: [true, false] };
        let text = own.to_json().unwrap();
        assert_eq!(text.to_string(), r#"{"off":["start"]}"#);
        assert_eq!(OwnWrap::from_json(Some(&text)).unwrap(), own);
        assert!(own.is_off(WallEnd::Start) && !own.is_off(WallEnd::End));
        let both = OwnWrap { off: [true, true] };
        let text = both.to_json().unwrap();
        assert_eq!(text.to_string(), r#"{"off":["start","end"]}"#);
        assert_eq!(OwnWrap::from_json(Some(&text)).unwrap(), both);
        let end = OwnWrap { off: [false, true] };
        assert_eq!(end.to_json().unwrap().to_string(), r#"{"off":["end"]}"#);
        assert_eq!(OwnWrap::default().to_json(), None);
        assert_eq!(OwnWrap::from_json(None).unwrap(), OwnWrap::default());
        for bad in [
            json!({}),
            json!({"off": []}),
            json!({"off": "start"}),
            json!({"off": ["middle"]}),
            json!({"off": [1]}),
            json!({"off": ["end", "start"]}),
            json!({"off": ["start", "start"]}),
            json!({"ends": "exterior"}),
            json!({"off": ["start"], "ends": "exterior"}),
        ] {
            assert!(OwnWrap::from_json(Some(&bad)).is_err(), "{bad}");
        }
    }

    /// A joint's displays, by view, write one spelling beside the other parts and read back;
    /// anything else is refused; they are the keeper's, whichever wall asks, and a joint or a view
    /// not listed takes the view's own setting.
    #[test]
    fn a_joints_displays_by_view_read_back_and_are_the_keepers() {
        let mut a = Joining::default();
        let views = |list: &[(&str, JoinDisplay)]| -> BTreeMap<String, JoinDisplay> {
            list.iter().map(|&(v, d)| (v.to_owned(), d)).collect()
        };
        a.display.insert(
            "b".to_owned(),
            views(&[("V-1", JoinDisplay::DontClean), ("V-2", JoinDisplay::Clean)]),
        );
        a.display
            .insert("c".to_owned(), views(&[("V-1", JoinDisplay::Clean)]));
        a.allowed = [true, false];
        let text = a.to_json().unwrap();
        assert_eq!(
            text.to_string(),
            r#"{"disallow":["end"],"display":{"b":{"V-1":"dont-clean","V-2":"clean"},"c":{"V-1":"clean"}}}"#
        );
        assert_eq!(Joining::from_json(Some(&text)).unwrap(), a);
        assert!(!a.is_default());
        for bad in [
            json!({"display": {}}),
            json!({"display": ["b"]}),
            json!({"display": {"b": "dont-clean"}}),
            json!({"display": {"b": {}}}),
            json!({"display": {"b": {"V-1": "tidy"}}}),
            json!({"display": {"b": {"V-1": 1}}}),
        ] {
            assert!(Joining::from_json(Some(&bad)).is_err(), "{bad}");
        }
        let b = Joining::default();
        for (me, other) in [(("b", &b), ("a", &a)), (("a", &a), ("b", &b))] {
            assert_eq!(
                Joining::displays_of(me, other)
                    .and_then(|v| v.get("V-1"))
                    .copied(),
                Some(JoinDisplay::DontClean)
            );
            assert!(Joining::drawn_uncleaned(me, other));
        }
        assert!(!Joining::drawn_uncleaned(("a", &a), ("c", &b)));
        // Held by the wall that is not the keeper, it is not read.
        let mut d = Joining::default();
        d.display
            .insert("a".to_owned(), views(&[("V-1", JoinDisplay::DontClean)]));
        assert_eq!(Joining::displays_of(("a", &b), ("d", &d)), None);
        assert!(!Joining::drawn_uncleaned(("a", &b), ("d", &d)));
        assert_eq!(Joining::displays_of(("a", &a), ("z", &b)), None);
        for display in JoinDisplay::ALL {
            assert_eq!(JoinDisplay::from_key(display.key()), Some(display));
        }
    }

    /// A joint's choice is the keeper's: the lower ID's, whichever wall asks.
    #[test]
    fn a_joint_is_kept_by_the_lower_id() {
        let mut a = Joining::default();
        a.with.insert(
            "b".to_owned(),
            Choice {
                kind: JoinKind::Butt,
                first: Some("b".to_owned()),
            },
        );
        let b = Joining::default();
        let from_a = Joining::choice_of(("a", &a), ("b", &b));
        let from_b = Joining::choice_of(("b", &b), ("a", &a));
        assert_eq!(from_a, from_b);
        assert_eq!(from_a.unwrap().kind, JoinKind::Butt);
        assert_eq!(keeper("b", "a"), "a");
    }
}
