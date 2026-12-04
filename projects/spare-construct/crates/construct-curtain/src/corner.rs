//! Where two curtain walls meet at a corner (job 14.1c, piece A126): one corner member stands at
//! the point they share, filling the corner's outside, built by one of them; the other's border
//! mullion at that end is left out (FORMAT.md, "Corners", and note CON-A4-F6-P1, "Corners").
//!
//! The rule ([`with_corners`], pure: the regenerator hands it the curtain walls of a level):
//!
//! - **Meeting.** Two free curtain walls (each with its own line of some length: not embedded,
//!   not a curtain system) meet at a corner where an end of one is exactly an end of the other.
//!   Two that run on in a straight line (their bodies either side of the point on one line) make
//!   no corner: each keeps its own border, the two clear of each other, and nothing is listed. A
//!   corner member stands there only when exactly two curtain walls end at the point, square to
//!   each other (the two lines' directions' dot product exactly zero), standing at the same base
//!   and of the same height; otherwise each keeps its own border and the corner is refused in
//!   words, listed with the edits that have no place ([`crate::Grid::unused`]).
//! - **The owner.** The member is a border-vertical mullion: it stands only where at least one of
//!   the two walls' types has one. Where neither has, each runs its parts to its own end, so the
//!   two overlap on the inside of the turn at any angle, and that is listed in words. Where one
//!   has, that wall owns the corner; where both have, the wall whose end meets the other's start
//!   owns it (walking along the two, the first), and where both end there or both start there,
//!   the wall of the lower ID. The member is the owner's border-vertical mullion profile, the
//!   owner builds it, and the other leaves its own border mullion at that end out.
//! - **The member.** In the owner's frame its box lies across where the owner's border mullion
//!   would (its offset and depth), and along from the far face of the other wall's band (the face
//!   away from the owner, as the owner's offset and depth would put it on the other wall) back by
//!   the profile's width: a corner profile 100 by 100 mm on the line of two walls is the square
//!   their bands share. A corner profile is turned to the corner (drawn for a member ending on its
//!   high `u` side and turning toward low `v`: mirrored in `u` at the owner's start, in `v` where
//!   the other wall runs toward the owner's exterior), so its outside corner is the corner's
//!   outside; any other profile stands as it is drawn. The member must close the corner: reach
//!   both walls' outer faces, at least as wide as both bands are deep (its own depth). One
//!   narrower (the 50 by 150 mm border of the default type) would leave the corner open at the
//!   sill and head, so both walls are refused in words ([`CurtainError::CornerOpen`]).
//! - **Meeting the member.** Each wall's panels and mullions that end at the corner end at the
//!   nearer of the member's material (`meet`'s rule, within the member's box across) and the
//!   mitre: the line through the member's box from the inside corner of the two walls' bands to
//!   the outside corner, taken at the part's own faces across, each end to the grid step on the
//!   part's side. A part that is not a slab (a door or an empty panel) ends at the nearer of the
//!   member's box and the mitre's ends. The two walls' parts lie on either side of the mitre, so
//!   none overlaps another or the member, and the two walls' panels meet on it.
//!
//! The corners are written into each wall's recipe as [`CORNERS_ARG`], derived and never stored;
//! a member made from one of the document's profiles has that profile's text copied into the
//! other wall's `profiles` argument from the owner's, so each wall reads it in itself. Exact on the
//! grid: the only roundings are the mitre's, each to the step on the part's side.

use crate::error::CurtainError;
use crate::length;
use crate::record::{SPEC_ARG, height_of, line_of};
use crate::spec::{CurtainSpec, Profile};
use crate::stored::{profile_json, profile_of_json};
use construct_model::geometry::Recipe;
use construct_params::Length;
use construct_profiles::{Outline, PROFILES_ARG};
use kit_core::Id;
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeSet;
use std::fmt;

/// The argument a curtain wall's corners are written into, derived and never stored.
pub const CORNERS_ARG: &str = "corners";

/// An end of a curtain wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    /// Where its line starts.
    Start,
    /// Where its line ends.
    End,
}

impl End {
    /// Its word, as the recipe holds it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            End::Start => "start",
            End::End => "end",
        }
    }

    fn of(word: &str) -> Option<End> {
        [End::Start, End::End]
            .into_iter()
            .find(|e| e.word() == word)
    }

    /// Which way along the wall it lies from the wall's body: minus at the start, plus at the end.
    fn sign(self) -> Sign {
        match self {
            End::Start => Sign::Minus,
            End::End => Sign::Plus,
        }
    }
}

/// One way or the other, along a wall or across it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    /// Toward a wall's end, or its exterior.
    Plus,
    /// Toward its start, or its interior.
    Minus,
}

impl Sign {
    /// The other way.
    fn opposite(self) -> Sign {
        match self {
            Sign::Plus => Sign::Minus,
            Sign::Minus => Sign::Plus,
        }
    }

    /// This way, turned the other way where `by` is minus.
    fn times(self, by: Sign) -> Sign {
        match by {
            Sign::Plus => self,
            Sign::Minus => self.opposite(),
        }
    }
}

impl fmt::Display for End {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

/// A side of a curtain wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Toward {
    /// Its exterior: the right, walking from its start to its end.
    Exterior,
    /// Its interior.
    Interior,
}

impl Toward {
    /// Its word, as the recipe holds it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Toward::Exterior => "exterior",
            Toward::Interior => "interior",
        }
    }

    fn of(word: &str) -> Option<Toward> {
        [Toward::Exterior, Toward::Interior]
            .into_iter()
            .find(|t| t.word() == word)
    }

    /// Which way across the wall it lies: plus toward the exterior, minus toward the interior.
    fn sign(self) -> Sign {
        match self {
            Toward::Exterior => Sign::Plus,
            Toward::Interior => Sign::Minus,
        }
    }
}

/// A corner at one end of a curtain wall, as its layout reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Corner {
    /// The other curtain wall.
    pub with: Id,
    /// The other wall's end at the corner.
    pub at: End,
    /// The side of this wall the other runs to.
    pub toward: Toward,
    /// Whether this wall builds the member.
    pub owner: bool,
    /// The member's profile: the owner's border-vertical mullion's.
    pub member: Profile,
}

/// A curtain wall's corners: the corner at each of its ends that has one, and the corners refused,
/// each in words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Corners {
    /// The corner at its start.
    pub start: Option<Corner>,
    /// The corner at its end.
    pub end: Option<Corner>,
    /// Each corner refused, in words.
    pub refused: Vec<String>,
}

impl Corners {
    /// The corner at `end`.
    #[must_use]
    pub fn at(&self, end: End) -> Option<&Corner> {
        match end {
            End::Start => self.start.as_ref(),
            End::End => self.end.as_ref(),
        }
    }

    fn set(&mut self, end: End, corner: Corner) {
        match end {
            End::Start => self.start = Some(corner),
            End::End => self.end = Some(corner),
        }
    }

    /// The first member made from one of the document's profiles that is not read in.
    #[must_use]
    pub fn unread(&self) -> Option<&Id> {
        [&self.start, &self.end]
            .into_iter()
            .flatten()
            .map(|c| &c.member)
            .find(|m| m.profile_id().is_some() && m.section().is_none())
            .and_then(Profile::profile_id)
    }

    /// The corners a filled recipe holds ([`CORNERS_ARG`]), each member made from one of the
    /// document's profiles read in from the profiles the recipe was handed; none when it holds no
    /// corners.
    ///
    /// # Errors
    /// [`CurtainError::Malformed`] for an argument not as [`with_corners`] writes it;
    /// [`CurtainError::Profile`] for a member's profile the recipe was not handed or that does not
    /// read; [`Profile::read_in`]'s refusals.
    pub fn of(recipe: &Recipe) -> Result<Corners, CurtainError> {
        let Some(arg) = recipe.args.get(CORNERS_ARG) else {
            return Ok(Corners::default());
        };
        let bad = |why: &str| CurtainError::Malformed(format!("{CORNERS_ARG}: {why}"));
        let object = arg.as_object().ok_or_else(|| bad("not an object"))?;
        let mut corners = Corners::default();
        for (key, value) in object {
            if key == "refused" {
                let list = value.as_array().ok_or_else(|| bad("refused is no list"))?;
                for words in list {
                    let words = words.as_str().ok_or_else(|| bad("a refusal is no text"))?;
                    corners.refused.push(words.to_owned());
                }
                continue;
            }
            let end = End::of(key).ok_or_else(|| bad("an end is start or end"))?;
            let text = |name: &str| {
                value
                    .get(name)
                    .and_then(Json::as_str)
                    .ok_or_else(|| bad(&format!("a corner's {name} is no text")))
            };
            let with = Id::parse(text("with")?).map_err(|e| bad(&e.to_string()))?;
            let at = End::of(text("at")?).ok_or_else(|| bad("at is start or end"))?;
            let toward =
                Toward::of(text("toward")?).ok_or_else(|| bad("toward is exterior or interior"))?;
            let owner = value
                .get("owner")
                .and_then(Json::as_bool)
                .ok_or_else(|| bad("owner is yes or no"))?;
            let member = value.get("member").ok_or_else(|| bad("no member"))?;
            let member = profile_of_json(member)?;
            let member = match member.profile_id() {
                Some(id) => {
                    let section = construct_profiles::profile_in(recipe, id).map_err(|why| {
                        CurtainError::Profile {
                            id: id.clone(),
                            why,
                        }
                    })?;
                    member.read_in(section)?
                }
                None => member,
            };
            corners.set(
                end,
                Corner {
                    with,
                    at,
                    toward,
                    owner,
                    member,
                },
            );
        }
        Ok(corners)
    }

    /// Its argument, as [`with_corners`] writes it; none for no corners.
    fn to_json(&self) -> Result<Option<Json>, CurtainError> {
        let mut out = Map::new();
        for end in [End::Start, End::End] {
            if let Some(c) = self.at(end) {
                out.insert(
                    end.word().to_owned(),
                    json!({
                        "with": c.with.as_str(),
                        "at": c.at.word(),
                        "toward": c.toward.word(),
                        "owner": c.owner,
                        "member": profile_json(&c.member)?,
                    }),
                );
            }
        }
        if !self.refused.is_empty() {
            out.insert("refused".to_owned(), json!(self.refused));
        }
        Ok((!out.is_empty()).then_some(Json::Object(out)))
    }
}

/// A curtain wall as the corner rule reads it: its ID, its filled recipe (its line, its height
/// and its type's grid and parts read in, its profiles handed) and the height its base stands at.
#[derive(Clone, Copy, Debug)]
pub struct Meeting<'a> {
    /// Its ID.
    pub id: &'a str,
    /// Its filled recipe.
    pub recipe: &'a Recipe,
    /// The height its base stands at.
    pub base: Length,
}

/// What the rule reads of a free curtain wall.
struct Read<'a> {
    meeting: Meeting<'a>,
    line: [[Length; 2]; 2],
    height: Option<Length>,
    border: Option<Profile>,
}

impl<'a> Read<'a> {
    /// None for a recipe with no line of its own (not a curtain wall, embedded, a curtain system)
    /// or a line of no length, which meets nothing.
    fn of(meeting: Meeting<'a>) -> Option<Read<'a>> {
        let recipe = meeting.recipe;
        let line = line_of(recipe).ok()?;
        if line[0] == line[1] {
            return None;
        }
        let border = recipe
            .args
            .get(SPEC_ARG)
            .and_then(Json::as_str)
            .and_then(|text| CurtainSpec::from_text(text).ok())
            .and_then(|spec| spec.mullions().border_vertical.clone());
        Some(Read {
            meeting,
            line,
            height: height_of(recipe).ok(),
            border,
        })
    }

    fn point(&self, end: End) -> [Length; 2] {
        let [start, finish] = self.line;
        match end {
            End::Start => start,
            End::End => finish,
        }
    }

    /// Its line's direction, in grid steps.
    fn direction(&self) -> [i128; 2] {
        let [[sx, sy], [ex, ey]] = self.line;
        [
            i128::from(ex.steps()).saturating_sub(i128::from(sx.steps())),
            i128::from(ey.steps()).saturating_sub(i128::from(sy.steps())),
        ]
    }

    /// Which way its body lies from its `end`: along its line from its start, back along it from
    /// its end.
    fn body(&self, end: End) -> [i128; 2] {
        let [x, y] = self.direction();
        match end {
            End::Start => [x, y],
            End::End => [x.saturating_neg(), y.saturating_neg()],
        }
    }
}

/// What stands where one curtain wall's end meets another's, the two alone there.
enum Meets {
    /// A corner member.
    Corner,
    /// Nothing, and nothing is listed: a straight run.
    Nothing,
    /// Nothing, listed in these words.
    Refused(String),
}

/// What stands where `other`'s `at` meets `mine`'s `end`, as the module header says. A straight
/// run, the two bodies either side of the point on one line, is no corner: each keeps its own
/// border, clear of the other's. With no border mullion on either, no member can stand there: each
/// runs its parts to its own end, so the two overlap on the inside of the turn, and that is listed.
fn meeting(mine: &Read<'_>, end: End, other: &Read<'_>, at: End) -> Meets {
    let id = other.meeting.id;
    let ([mx, my], [tx, ty]) = (mine.body(end), other.body(at));
    let across = mx.saturating_mul(ty).saturating_sub(my.saturating_mul(tx));
    let along = mx.saturating_mul(tx).saturating_add(my.saturating_mul(ty));
    if across == 0 && along.is_negative() {
        return Meets::Nothing;
    }
    if other.meeting.base != mine.meeting.base
        || other.height.is_none()
        || other.height != mine.height
    {
        return Meets::Refused(format!(
            "it meets {id} at its {end}, standing at another base or height: a corner member \
             stands only where two curtain walls of one base and height meet, so each keeps its \
             own border"
        ));
    }
    if mine.border.is_none() && other.border.is_none() {
        return Meets::Refused(format!(
            "it meets {id} at its {end}, and neither has a border-vertical mullion to stand there \
             as a corner member: each runs to its own end, so the two overlap there"
        ));
    }
    if along != 0 {
        return Meets::Refused(format!(
            "it meets {id} at its {end} at an angle other than a right angle: a corner member \
             stands only where two curtain walls meet square, so each keeps its own border"
        ));
    }
    Meets::Corner
}

/// `me`'s filled recipe with its corners among `others` (the curtain walls of its level, `me`
/// among them or not) written into [`CORNERS_ARG`], as the module header says, any corners it was
/// handed dropped first; and the IDs of the others that end where it ends, each read for it (the
/// regenerator lists them, so a change to any builds it again). A recipe that is not a free
/// curtain wall's, or does not read, is returned without corners.
///
/// # Errors
/// [`CurtainError::Malformed`] only if a member does not write, which it does.
pub fn with_corners(
    me: &Meeting<'_>,
    others: &[Meeting<'_>],
) -> Result<(Recipe, BTreeSet<String>), CurtainError> {
    let mut recipe = me.recipe.clone();
    recipe.args.remove(CORNERS_ARG);
    let mut read = BTreeSet::new();
    let Some(mine) = Read::of(*me) else {
        return Ok((recipe, read));
    };
    let others: Vec<Read<'_>> = others
        .iter()
        .filter(|o| o.id != me.id)
        .filter_map(|o| Read::of(*o))
        .collect();
    let mut corners = Corners::default();
    for end in [End::Start, End::End] {
        let point = mine.point(end);
        let met: Vec<(&Read<'_>, End)> = others
            .iter()
            .flat_map(|o| [End::Start, End::End].map(|e| (o, e)))
            .filter(|(o, e)| o.point(*e) == point)
            .collect();
        read.extend(met.iter().map(|(o, _)| o.meeting.id.to_owned()));
        let [(other, at)] = met.as_slice() else {
            if !met.is_empty() {
                let ids: Vec<&str> = met.iter().map(|(o, _)| o.meeting.id).collect();
                corners.refused.push(format!(
                    "{} curtain walls meet its {end} ({}): a corner member stands only where two \
                     meet, so each keeps its own border",
                    met.len().saturating_add(1),
                    ids.join(", ")
                ));
            }
            continue;
        };
        let (other, at) = (*other, *at);
        match meeting(&mine, end, other, at) {
            Meets::Corner => {}
            Meets::Nothing => continue,
            Meets::Refused(words) => {
                corners.refused.push(words);
                continue;
            }
        }
        let id = other.meeting.id;
        // The owner: the wall with a border-vertical mullion; of two, the one whose end meets
        // the other's start, else the lower ID.
        let owner = match (&mine.border, &other.border) {
            (Some(_), None) => true,
            (None, Some(_)) => false,
            _ => match (end, at) {
                (End::End, End::Start) => true,
                (End::Start, End::End) => false,
                _ => me.id < id,
            },
        };
        let member = if owner { &mine.border } else { &other.border };
        let Some(member) = member.clone() else {
            continue;
        };
        // Which side of this wall the other runs to: its body's direction from the point, across
        // this wall's right (dy, -dx); never zero, the two being square and of some length.
        let ([dx, dy], [tx, ty]) = (mine.direction(), other.body(at));
        let right = dy.saturating_mul(tx).saturating_sub(dx.saturating_mul(ty));
        let toward = if right.is_positive() {
            Toward::Exterior
        } else {
            Toward::Interior
        };
        if !owner && let Some(pid) = member.profile_id() {
            copy_profile(&mut recipe, other.meeting.recipe, pid);
        }
        corners.set(
            end,
            Corner {
                with: Id::parse(id).map_err(|e| CurtainError::Malformed(e.to_string()))?,
                at,
                toward,
                owner,
                member,
            },
        );
    }
    if let Some(arg) = corners.to_json()? {
        recipe.args.insert(CORNERS_ARG.to_owned(), arg);
    }
    Ok((recipe, read))
}

/// `recipe` handed the text of the profile `id` that `from` was handed (construct-profiles'
/// [`PROFILES_ARG`]), `null` where `from` was handed none.
fn copy_profile(recipe: &mut Recipe, from: &Recipe, id: &Id) {
    let text = from
        .args
        .get(PROFILES_ARG)
        .and_then(|p| p.get(id.as_str()))
        .cloned()
        .unwrap_or(Json::Null);
    let mut profiles = recipe
        .args
        .get(PROFILES_ARG)
        .and_then(Json::as_object)
        .cloned()
        .unwrap_or_default();
    profiles.insert(id.as_str().to_owned(), text);
    recipe
        .args
        .insert(PROFILES_ARG.to_owned(), Json::Object(profiles));
}

/// A corner member as one curtain wall's layout reads it, in that wall's frame (along it from its
/// start, across it toward its exterior).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CornerLine {
    /// The other curtain wall.
    pub with: Id,
    /// Whether this wall builds the member.
    pub owner: bool,
    /// The member's box along this wall, low then high.
    pub along: [Length; 2],
    /// The member's box across this wall, low then high.
    pub across: [Length; 2],
    /// The member's material's outline (its profile's outer ring, or its box's corners for a
    /// profile that fills its box), anticlockwise.
    pub ring: Vec<[Length; 2]>,
    /// The mitre: from the inside corner of the two walls' bands to the outside corner.
    pub mitre: [[Length; 2]; 2],
    /// For the owner, a member made from a profile that does not fill its box: its outline about
    /// its box's middle, turned to the corner, as its solid carries it.
    pub section: Option<Outline>,
}

fn sum(a: Length, b: Length) -> Result<Length, CurtainError> {
    length::sum(a, b).ok_or(CurtainError::OutOfRange)
}

fn difference(a: Length, b: Length) -> Result<Length, CurtainError> {
    length::difference(a, b).ok_or(CurtainError::OutOfRange)
}

/// `l` one way (`sign` plus) or the other.
fn signed(sign: Sign, l: Length) -> Result<Length, CurtainError> {
    match sign {
        Sign::Plus => Ok(l),
        Sign::Minus => length::negated(l).ok_or(CurtainError::OutOfRange),
    }
}

/// `[a, b]` one way or the other, low then high.
fn span(sign: Sign, [a, b]: [Length; 2]) -> Result<[Length; 2], CurtainError> {
    let (a, b) = (signed(sign, a)?, signed(sign, b)?);
    Ok([a.min(b), a.max(b)])
}

/// The corner at this wall's `end` (`at` along its line: 0 or its length) in this wall's frame,
/// as the module header says.
///
/// # Errors
/// [`CurtainError::CornerOpen`] for a member narrower than it is deep, which does not close the
/// corner; [`CurtainError::Profile`] where a corner profile does not turn (never, for a profile
/// within construct-profiles' sizes); [`CurtainError::OutOfRange`] for arithmetic beyond a length.
pub(crate) fn view(corner: &Corner, end: End, at: Length) -> Result<CornerLine, CurtainError> {
    let (width, depth) = (corner.member.width(), corner.member.depth());
    if width < depth {
        return Err(CurtainError::CornerOpen {
            with: corner.with.clone(),
            end,
            owner: corner.owner,
            width,
            depth,
        });
    }
    // The other wall's direction is `turn` times the owner's right; the owner's corner is at its
    // `way` end (plus its end, minus its start), the other wall running to its `side` (plus its
    // exterior).
    let mine = end.sign();
    let turn_mine = corner.toward.sign().opposite().times(corner.at.sign());
    let (turn, way, side) = if corner.owner {
        (turn_mine, mine, corner.toward.sign())
    } else {
        (
            turn_mine.opposite(),
            corner.at.sign(),
            mine.times(turn_mine),
        )
    };
    // In the owner's frame, from the corner's point along it: the other's right is -turn along it.
    let back = turn.opposite();
    let member = &corner.member;
    let half = |l: Length| length::half(l).ok_or(CurtainError::OutOfRange);
    let (offset, half_depth, half_width) = (
        member.offset(),
        half(member.depth())?,
        half(member.width())?,
    );
    let across = [difference(offset, half_depth)?, sum(offset, half_depth)?];
    let line = signed(back, offset)?;
    let outer = sum(line, signed(way, half_depth)?)?;
    let along = match way {
        Sign::Plus => [difference(outer, member.width())?, outer],
        Sign::Minus => [outer, sum(outer, member.width())?],
    };
    let mitre = [
        [
            difference(line, signed(way, half_depth)?)?,
            sum(offset, signed(side, half_depth)?)?,
        ],
        [outer, difference(offset, signed(side, half_depth)?)?],
    ];
    let middle = difference(outer, signed(way, half_width)?)?;
    let section = match (member.section(), member.profile_id()) {
        (Some(section), Some(id)) if !section.is_rectangle() => {
            let turned = |outline: Result<Outline, construct_profiles::ProfileError>| {
                outline.map_err(|why| CurtainError::Profile {
                    id: id.clone(),
                    why,
                })
            };
            let mut outline = section.outline().clone();
            if section.is_corner() && way == Sign::Minus {
                outline = turned(outline.mirrored())?;
            }
            if section.is_corner() && side == Sign::Plus {
                outline = turned(outline.flipped())?;
            }
            Some(outline)
        }
        _ => None,
    };
    let ring: Vec<[Length; 2]> = if let Some(outline) = &section {
        outline
            .outer()
            .iter()
            .map(|&[u, v]| Ok([sum(middle, u)?, sum(offset, v)?]))
            .collect::<Result<_, CurtainError>>()?
    } else {
        let ([u0, u1], [v0, v1]) = (along, across);
        vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]]
    };
    // Into this wall's frame: the owner's as it is, from its point; the other's turned a quarter
    // (its along is turn times the owner's across, its across -turn times the owner's along).
    let place = |[u, v]: [Length; 2]| -> Result<[Length; 2], CurtainError> {
        if corner.owner {
            Ok([sum(at, u)?, v])
        } else {
            Ok([sum(at, signed(turn, v)?)?, signed(back, u)?])
        }
    };
    let (along, across) = if corner.owner {
        let [low, high] = along;
        ([sum(at, low)?, sum(at, high)?], across)
    } else {
        let [low, high] = span(turn, across)?;
        ([sum(at, low)?, sum(at, high)?], span(back, along)?)
    };
    let [inner, outer] = mitre;
    Ok(CornerLine {
        with: corner.with.clone(),
        owner: corner.owner,
        along,
        across,
        ring: ring
            .into_iter()
            .map(place)
            .collect::<Result<_, CurtainError>>()?,
        mitre: [place(inner)?, place(outer)?],
        section: section.filter(|_| corner.owner),
    })
}

/// Where a part lying `side` of a corner member ends, along this wall, filling `across` (none for
/// a part that is not a slab), as the module header says.
///
/// # Errors
/// [`CurtainError::OutOfRange`] for arithmetic beyond a length.
pub(crate) fn meets(
    corner: &CornerLine,
    side: crate::meet::Side,
    across: Option<[Length; 2]>,
) -> Result<Length, CurtainError> {
    use crate::meet::Side;
    let nearer = |a: Length, b: Length| match side {
        Side::Before => a.min(b),
        Side::After => a.max(b),
    };
    let [low, high] = corner.along;
    let [inner, outer] = corner.mitre;
    let Some([from, to]) = across else {
        let edge = match side {
            Side::Before => low,
            Side::After => high,
        };
        let [inner_u, _] = inner;
        let [outer_u, _] = outer;
        return Ok(nearer(nearer(edge, inner_u), outer_u));
    };
    let mitre = |v: Length| {
        length::edge_at(inner, outer, v, side == Side::After).ok_or(CurtainError::OutOfRange)
    };
    let mut end = nearer(mitre(from)?, mitre(to)?);
    let [box_low, box_high] = corner.across;
    let strip = [from.max(box_low), to.min(box_high)];
    if let Some(u) = crate::meet::touch(&corner.ring, strip, side)? {
        end = nearer(end, u);
    }
    Ok(end)
}
