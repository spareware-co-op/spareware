//! A profile as text, in one spelling (FORMAT.md beside this crate): what a profile's record holds
//! and what a member's recipe is handed. Only the shape and its sizes are written; the outline is
//! worked out again when the text is read, so the two can never disagree.

use crate::error::ProfileError;
use crate::shape::{Profile, Shape};
use construct_params::{Length, Value};
use serde::{Deserialize, Serialize};

/// The version of the text this crate writes. We may stop writing an old version; we never stop
/// reading it.
pub const FORMAT_VERSION: u32 = 1;

/// The text, field for field, in the order it is written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    profile: StoredShape,
}

/// A shape as it is stored: its word, then its sizes, each a stored length.
#[derive(Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "kebab-case", deny_unknown_fields)]
enum StoredShape {
    Rectangle {
        width: String,
        depth: String,
    },
    Circle {
        diameter: String,
    },
    Angle {
        width: String,
        depth: String,
        thickness: String,
    },
    Tee {
        width: String,
        depth: String,
        flange: String,
        web: String,
    },
    I {
        width: String,
        depth: String,
        flange: String,
        web: String,
    },
    #[serde(rename = "box")]
    Hollow {
        width: String,
        depth: String,
        wall: String,
    },
    Own {
        outline: Vec<[String; 2]>,
    },
    CornerAngle {
        width: String,
        depth: String,
        thickness: String,
    },
    CornerV {
        size: String,
        thickness: String,
    },
    CornerTrapezoid {
        size: String,
        cut: String,
    },
    CornerRound {
        radius: String,
    },
}

/// A length in construct-params' stored spelling (`length:<payload>`).
fn write(a: Length) -> String {
    Value::Length(a).stored()
}

/// A stored length, or the refusal naming what it is.
fn read(text: &str, what: &str) -> Result<Length, ProfileError> {
    match Value::from_stored(text) {
        Some(Value::Length(length)) => Ok(length),
        _ => Err(ProfileError::Malformed(format!(
            "the {what} {text:?} is not a stored length"
        ))),
    }
}

fn to_stored(shape: &Shape) -> StoredShape {
    match shape {
        Shape::Rectangle { width, depth } => StoredShape::Rectangle {
            width: write(*width),
            depth: write(*depth),
        },
        Shape::Circle { diameter } => StoredShape::Circle {
            diameter: write(*diameter),
        },
        Shape::Angle {
            width,
            depth,
            thickness,
        } => StoredShape::Angle {
            width: write(*width),
            depth: write(*depth),
            thickness: write(*thickness),
        },
        Shape::Tee {
            width,
            depth,
            flange,
            web,
        } => StoredShape::Tee {
            width: write(*width),
            depth: write(*depth),
            flange: write(*flange),
            web: write(*web),
        },
        Shape::I {
            width,
            depth,
            flange,
            web,
        } => StoredShape::I {
            width: write(*width),
            depth: write(*depth),
            flange: write(*flange),
            web: write(*web),
        },
        Shape::Hollow { width, depth, wall } => StoredShape::Hollow {
            width: write(*width),
            depth: write(*depth),
            wall: write(*wall),
        },
        Shape::Own { outline } => StoredShape::Own {
            outline: outline.iter().map(|&[u, v]| [write(u), write(v)]).collect(),
        },
        Shape::CornerAngle {
            width,
            depth,
            thickness,
        } => StoredShape::CornerAngle {
            width: write(*width),
            depth: write(*depth),
            thickness: write(*thickness),
        },
        Shape::CornerV { size, thickness } => StoredShape::CornerV {
            size: write(*size),
            thickness: write(*thickness),
        },
        Shape::CornerTrapezoid { size, cut } => StoredShape::CornerTrapezoid {
            size: write(*size),
            cut: write(*cut),
        },
        Shape::CornerRound { radius } => StoredShape::CornerRound {
            radius: write(*radius),
        },
    }
}

fn from_stored(stored: &StoredShape) -> Result<Shape, ProfileError> {
    Ok(match stored {
        StoredShape::Rectangle { width, depth } => Shape::Rectangle {
            width: read(width, "width")?,
            depth: read(depth, "depth")?,
        },
        StoredShape::Circle { diameter } => Shape::Circle {
            diameter: read(diameter, "diameter")?,
        },
        StoredShape::Angle {
            width,
            depth,
            thickness,
        } => Shape::Angle {
            width: read(width, "width")?,
            depth: read(depth, "depth")?,
            thickness: read(thickness, "thickness")?,
        },
        StoredShape::Tee {
            width,
            depth,
            flange,
            web,
        } => Shape::Tee {
            width: read(width, "width")?,
            depth: read(depth, "depth")?,
            flange: read(flange, "flange")?,
            web: read(web, "web")?,
        },
        StoredShape::I {
            width,
            depth,
            flange,
            web,
        } => Shape::I {
            width: read(width, "width")?,
            depth: read(depth, "depth")?,
            flange: read(flange, "flange")?,
            web: read(web, "web")?,
        },
        StoredShape::Hollow { width, depth, wall } => Shape::Hollow {
            width: read(width, "width")?,
            depth: read(depth, "depth")?,
            wall: read(wall, "wall")?,
        },
        StoredShape::Own { outline } => Shape::Own {
            outline: outline
                .iter()
                .map(|[u, v]| Ok([read(u, "corner")?, read(v, "corner")?]))
                .collect::<Result<_, ProfileError>>()?,
        },
        StoredShape::CornerAngle {
            width,
            depth,
            thickness,
        } => Shape::CornerAngle {
            width: read(width, "width")?,
            depth: read(depth, "depth")?,
            thickness: read(thickness, "thickness")?,
        },
        StoredShape::CornerV { size, thickness } => Shape::CornerV {
            size: read(size, "size")?,
            thickness: read(thickness, "thickness")?,
        },
        StoredShape::CornerTrapezoid { size, cut } => Shape::CornerTrapezoid {
            size: read(size, "size")?,
            cut: read(cut, "cut")?,
        },
        StoredShape::CornerRound { radius } => Shape::CornerRound {
            radius: read(radius, "radius")?,
        },
    })
}

impl Profile {
    /// Its text: compact JSON with the fields in a fixed order, so the same profile always gives
    /// the same bytes.
    ///
    /// # Errors
    /// [`ProfileError::Malformed`] only if the JSON writer fails, which it does not for this data.
    pub fn to_text(&self) -> Result<String, ProfileError> {
        let stored = Stored {
            version: FORMAT_VERSION,
            profile: to_stored(self.shape()),
        };
        serde_json::to_string(&stored).map_err(|e| ProfileError::Malformed(e.to_string()))
    }

    /// Reads the text [`Profile::to_text`] writes. Anything else is refused, never repaired: other
    /// spacing, field order, a field missing or added, a version this crate does not know, a
    /// person's outline not as it is kept, or sizes the checks refuse.
    ///
    /// # Errors
    /// [`ProfileError::Malformed`] for text not in its one spelling; any refusal of
    /// [`Profile::new`].
    pub fn from_text(text: &str) -> Result<Profile, ProfileError> {
        let stored: Stored =
            serde_json::from_str(text).map_err(|e| ProfileError::Malformed(e.to_string()))?;
        if stored.version != FORMAT_VERSION {
            return Err(ProfileError::Malformed(format!(
                "version {} is not one this crate reads",
                stored.version
            )));
        }
        let profile = Profile::new(from_stored(&stored.profile)?)?;
        if profile.to_text()? != text {
            return Err(ProfileError::Malformed(
                "the text is not in its one spelling".to_owned(),
            ));
        }
        Ok(profile)
    }
}
