//! A curtain wall type's grid and parts as text, in one spelling (FORMAT.md beside this crate). The
//! text is kept in the type's system block under the owner tag [`OWNER`]; construct-types stores
//! it untouched and never reads inside it. A panel is spelt the same here and in a wall's swapped
//! panels ([`crate::Edits`]).

use crate::error::CurtainError;
use crate::grid::{Justify, Layout};
use crate::length;
use crate::spec::{Crossing, CurtainSpec, DoorPanel, Infill, Mullions, Panel, Profile, Slot};
use construct_materials::MaterialId;
use construct_params::Value;
use kit_core::Id;
use serde::{Deserialize, Serialize};

/// The owner tag of a curtain wall type's system block: its props key is `@system.curtain`.
pub const OWNER: &str = "curtain";

/// The version of the text this crate writes for a grid that is not turned. We may stop writing
/// an old version; we never stop reading it.
pub const FORMAT_VERSION: u32 = 1;

/// The version of the text this crate writes for a grid turned in its face (sloped glazing and
/// curtain systems, CON-A4-F6-P2): version 1's fields and the turn after them. A grid that is not
/// turned is written as version 1, so every type written before is the same bytes.
pub const TURNED_VERSION: u32 = 2;

/// The version of the text this crate writes for a type with a mullion made from one of the
/// document's profiles (job 14.1c): version 1's fields, or version 2's for a turned grid, where a
/// mullion may name a profile. A type whose mullions are all rectangles is written as version 1 or
/// 2, so every type written before is the same bytes.
pub const PROFILES_VERSION: u32 = 3;

/// The version of the text this crate writes for a type whose two ends' mullions differ, or whose
/// foot's and head's do (job 14.1d): version 3's fields, with `mullions` naming each of the four
/// borders on its own in place of the two pairs; its grid may be turned and its mullions made from
/// profiles. A type whose borders are alike each way is written as version 1, 2 or 3, so every type
/// written before is the same bytes.
pub const BORDERS_VERSION: u32 = 4;

/// The text, field for field, in the order it is written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    vertical: StoredLayout,
    horizontal: StoredLayout,
    panel: StoredPanel,
    mullions: StoredMullions,
    crossing: Crossing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    angle: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "layout", rename_all = "lowercase", deny_unknown_fields)]
enum StoredLayout {
    None,
    Spacing { spacing: String, justify: Justify },
    Count { count: u32 },
    Most { spacing: String },
}

/// A panel as it is stored, in a type and in a wall's swaps.
#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum StoredPanel {
    Glazed {
        thickness: String,
        offset: String,
        material: MaterialId,
    },
    Solid {
        thickness: String,
        offset: String,
        material: MaterialId,
    },
    Empty,
    Door {
        family: String,
        #[serde(rename = "type")]
        ty: String,
    },
}

/// A type's mullions as they are stored: each pair of borders once (versions 1 to 3), or each
/// border on its own (version 4).
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum StoredMullions {
    Paired(PairedMullions),
    Own(OwnMullions),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PairedMullions {
    #[serde(rename = "interior-vertical")]
    interior_vertical: Option<StoredProfile>,
    #[serde(rename = "interior-horizontal")]
    interior_horizontal: Option<StoredProfile>,
    #[serde(rename = "border-vertical")]
    border_vertical: Option<StoredProfile>,
    #[serde(rename = "border-horizontal")]
    border_horizontal: Option<StoredProfile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OwnMullions {
    #[serde(rename = "interior-vertical")]
    interior_vertical: Option<StoredProfile>,
    #[serde(rename = "interior-horizontal")]
    interior_horizontal: Option<StoredProfile>,
    #[serde(rename = "border-start")]
    border_start: Option<StoredProfile>,
    #[serde(rename = "border-end")]
    border_end: Option<StoredProfile>,
    #[serde(rename = "border-foot")]
    border_foot: Option<StoredProfile>,
    #[serde(rename = "border-head")]
    border_head: Option<StoredProfile>,
}

/// A mullion profile as it is stored: a rectangle, or (version 3) made from one of the document's
/// profiles, named by its id.
#[derive(Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "lowercase", deny_unknown_fields)]
enum StoredProfile {
    Rectangle {
        width: String,
        depth: String,
        offset: String,
        material: MaterialId,
    },
    Profile {
        profile: String,
        offset: String,
        material: MaterialId,
    },
}

/// A stored length, or the refusal naming what it is.
fn read(text: &str, what: &str) -> Result<construct_params::Length, CurtainError> {
    length::read(text).ok_or_else(|| {
        CurtainError::Malformed(format!("the {what} {text:?} is not a stored length"))
    })
}

fn layout_to_stored(layout: Layout) -> StoredLayout {
    match layout {
        Layout::None => StoredLayout::None,
        Layout::Spacing { spacing, justify } => StoredLayout::Spacing {
            spacing: length::write(spacing),
            justify,
        },
        Layout::Count { count } => StoredLayout::Count { count },
        Layout::Most { spacing } => StoredLayout::Most {
            spacing: length::write(spacing),
        },
    }
}

fn layout_from_stored(stored: &StoredLayout) -> Result<Layout, CurtainError> {
    Ok(match stored {
        StoredLayout::None => Layout::None,
        StoredLayout::Spacing { spacing, justify } => Layout::Spacing {
            spacing: read(spacing, "spacing")?,
            justify: *justify,
        },
        StoredLayout::Count { count } => Layout::Count { count: *count },
        StoredLayout::Most { spacing } => Layout::Most {
            spacing: read(spacing, "spacing")?,
        },
    })
}

/// A panel as it is stored.
pub(crate) fn panel_to_stored(panel: &Panel) -> StoredPanel {
    match panel {
        Panel::Glazed(infill) => StoredPanel::Glazed {
            thickness: length::write(infill.thickness()),
            offset: length::write(infill.offset()),
            material: infill.material().clone(),
        },
        Panel::Solid(infill) => StoredPanel::Solid {
            thickness: length::write(infill.thickness()),
            offset: length::write(infill.offset()),
            material: infill.material().clone(),
        },
        Panel::Empty => StoredPanel::Empty,
        Panel::Door(door) => StoredPanel::Door {
            family: door.family().as_str().to_owned(),
            ty: door.ty().as_str().to_owned(),
        },
    }
}

/// A panel read from its stored form, checked.
pub(crate) fn panel_from_stored(stored: &StoredPanel) -> Result<Panel, CurtainError> {
    Ok(match stored {
        StoredPanel::Glazed {
            thickness,
            offset,
            material,
        } => Panel::Glazed(Infill::new(
            read(thickness, "panel thickness")?,
            read(offset, "panel offset")?,
            material.clone(),
        )?),
        StoredPanel::Solid {
            thickness,
            offset,
            material,
        } => Panel::Solid(Infill::new(
            read(thickness, "panel thickness")?,
            read(offset, "panel offset")?,
            material.clone(),
        )?),
        StoredPanel::Empty => Panel::Empty,
        StoredPanel::Door { family, ty } => Panel::Door(DoorPanel::new(family, ty)?),
    })
}

fn profile_to_stored(profile: Option<&Profile>) -> Option<StoredProfile> {
    profile.map(|p| match p.profile_id() {
        None => StoredProfile::Rectangle {
            width: length::write(p.width()),
            depth: length::write(p.depth()),
            offset: length::write(p.offset()),
            material: p.material().clone(),
        },
        Some(id) => StoredProfile::Profile {
            profile: id.as_str().to_owned(),
            offset: length::write(p.offset()),
            material: p.material().clone(),
        },
    })
}

/// A type's mullions as they are stored: each pair once where its borders are alike each way.
fn mullions_to_stored(mullions: &Mullions) -> StoredMullions {
    let to = |slot| profile_to_stored(mullions.get(slot));
    if mullions.is_paired() {
        StoredMullions::Paired(PairedMullions {
            interior_vertical: to(Slot::InteriorVertical),
            interior_horizontal: to(Slot::InteriorHorizontal),
            border_vertical: to(Slot::BorderStart),
            border_horizontal: to(Slot::BorderFoot),
        })
    } else {
        StoredMullions::Own(OwnMullions {
            interior_vertical: to(Slot::InteriorVertical),
            interior_horizontal: to(Slot::InteriorHorizontal),
            border_start: to(Slot::BorderStart),
            border_end: to(Slot::BorderEnd),
            border_foot: to(Slot::BorderFoot),
            border_head: to(Slot::BorderHead),
        })
    }
}

/// A type's mullions read from their stored form, checked; a pair's one profile at both of its
/// borders.
fn mullions_from_stored(stored: &StoredMullions) -> Result<Mullions, CurtainError> {
    match stored {
        StoredMullions::Paired(m) => Ok(Mullions::paired(
            profile_from_stored(m.interior_vertical.as_ref())?,
            profile_from_stored(m.interior_horizontal.as_ref())?,
            profile_from_stored(m.border_vertical.as_ref())?,
            profile_from_stored(m.border_horizontal.as_ref())?,
        )),
        StoredMullions::Own(m) => Ok(Mullions {
            interior_vertical: profile_from_stored(m.interior_vertical.as_ref())?,
            interior_horizontal: profile_from_stored(m.interior_horizontal.as_ref())?,
            border_start: profile_from_stored(m.border_start.as_ref())?,
            border_end: profile_from_stored(m.border_end.as_ref())?,
            border_foot: profile_from_stored(m.border_foot.as_ref())?,
            border_head: profile_from_stored(m.border_head.as_ref())?,
        }),
    }
}

fn profile_from_stored(stored: Option<&StoredProfile>) -> Result<Option<Profile>, CurtainError> {
    stored
        .map(|p| match p {
            StoredProfile::Rectangle {
                width,
                depth,
                offset,
                material,
            } => Profile::rectangle(
                read(width, "mullion width")?,
                read(depth, "mullion depth")?,
                read(offset, "mullion offset")?,
                material.clone(),
            ),
            StoredProfile::Profile {
                profile,
                offset,
                material,
            } => Profile::made_from(
                Id::parse(profile).map_err(|e| {
                    CurtainError::Malformed(format!("the profile {profile:?}: {e}"))
                })?,
                read(offset, "mullion offset")?,
                material.clone(),
            ),
        })
        .transpose()
}

/// A mullion profile as it is stored in a type, as JSON: what a corner carries of the member its
/// owner's type gives it (`crate::corner`).
pub(crate) fn profile_json(profile: &Profile) -> Result<serde_json::Value, CurtainError> {
    serde_json::to_value(profile_to_stored(Some(profile)))
        .map_err(|e| CurtainError::Malformed(e.to_string()))
}

/// A mullion profile read from the JSON [`profile_json`] writes, checked; not yet read in.
pub(crate) fn profile_of_json(json: &serde_json::Value) -> Result<Profile, CurtainError> {
    let stored: StoredProfile = serde_json::from_value(json.clone())
        .map_err(|e| CurtainError::Malformed(format!("a corner's member: {e}")))?;
    profile_from_stored(Some(&stored))?.ok_or(CurtainError::OutOfRange)
}

impl CurtainSpec {
    /// Its text: compact JSON with the fields in a fixed order, so the same grid and parts always
    /// give the same bytes.
    ///
    /// # Errors
    /// [`CurtainError::Malformed`] only if the JSON writer fails, which it does not for this data.
    pub fn to_text(&self) -> Result<String, CurtainError> {
        let stored = Stored {
            version: FORMAT_VERSION,
            vertical: layout_to_stored(self.layout(crate::Direction::Vertical)),
            horizontal: layout_to_stored(self.layout(crate::Direction::Horizontal)),
            panel: panel_to_stored(self.panel()),
            mullions: mullions_to_stored(self.mullions()),
            crossing: self.crossing(),
            angle: None,
        };
        let stored = if self.is_turned() {
            Stored {
                version: TURNED_VERSION,
                angle: Some(Value::Angle(self.turn()).stored()),
                ..stored
            }
        } else {
            stored
        };
        let stored = if self.profiles_named().is_empty() {
            stored
        } else {
            Stored {
                version: PROFILES_VERSION,
                ..stored
            }
        };
        let stored = if self.mullions().is_paired() {
            stored
        } else {
            Stored {
                version: BORDERS_VERSION,
                ..stored
            }
        };
        serde_json::to_string(&stored).map_err(|e| CurtainError::Malformed(e.to_string()))
    }

    /// Reads the text [`CurtainSpec::to_text`] writes. Anything else is refused, never repaired:
    /// other spacing, field order, a field missing or added, a version this crate does not know,
    /// borders named on their own in a version before 4 or in pairs in version 4, or a grid or
    /// part the checks refuse.
    ///
    /// # Errors
    /// [`CurtainError::Malformed`] for text not in its one spelling; any refusal of the checks
    /// ([`CurtainSpec::new`], [`Profile::rectangle`], [`Infill::new`], [`DoorPanel::new`]).
    pub fn from_text(text: &str) -> Result<CurtainSpec, CurtainError> {
        let stored: Stored =
            serde_json::from_str(text).map_err(|e| CurtainError::Malformed(e.to_string()))?;
        let turn = match (stored.version, stored.angle.as_deref()) {
            (FORMAT_VERSION | PROFILES_VERSION | BORDERS_VERSION, None) => None,
            (TURNED_VERSION | PROFILES_VERSION | BORDERS_VERSION, Some(text)) => {
                match Value::from_stored(text) {
                    Some(Value::Angle(turn)) => Some(turn),
                    _ => {
                        return Err(CurtainError::Malformed(format!(
                            "the turn {text:?} is not a stored angle"
                        )));
                    }
                }
            }
            (FORMAT_VERSION | TURNED_VERSION, _) => {
                return Err(CurtainError::Malformed(format!(
                    "version {} holds {} turn",
                    stored.version,
                    if stored.version == FORMAT_VERSION {
                        "no"
                    } else {
                        "a"
                    }
                )));
            }
            (version, _) => {
                return Err(CurtainError::Malformed(format!(
                    "version {version} is not one this crate reads"
                )));
            }
        };
        let own = matches!(stored.mullions, StoredMullions::Own(_));
        if own != (stored.version == BORDERS_VERSION) {
            return Err(CurtainError::Malformed(format!(
                "version {} names a type's borders {}",
                stored.version,
                if own { "each on its own" } else { "in pairs" }
            )));
        }
        let mullions = mullions_from_stored(&stored.mullions)?;
        let spec = CurtainSpec::new(
            layout_from_stored(&stored.vertical)?,
            layout_from_stored(&stored.horizontal)?,
            panel_from_stored(&stored.panel)?,
            mullions,
            stored.crossing,
        )?;
        let spec = match turn {
            Some(turn) => spec.with_turn(turn)?,
            None => spec,
        };
        if spec.to_text()? != text {
            return Err(CurtainError::Malformed(
                "the text is not in its one spelling".to_owned(),
            ));
        }
        Ok(spec)
    }
}
