//! The project's table of fill patterns: the standard set, which is always there and cannot be
//! changed, and the project's own.
//!
//! Patterns are referred to by *name* wherever a drawing is described (a material's fill, a filled
//! region, a view's rule), so a name is unique across the standard set and the project's own, and a
//! pattern keeps its permanent ID through a rename. A project's own patterns get IDs from
//! [`FIRST_USER_FILL_ID`] up; an ID is never given out twice.
//!
//! **Stored form.** Only the project's own patterns are stored, `{"format":1,"next_id":n,
//! "patterns":[...]}`, in ID order, no spare space: the same table is always the same bytes, and a
//! reader refuses any other spelling. The standard set is the program's own and so can grow
//! without a project's stored table changing. If a later standard pattern takes a name a project's
//! own pattern already has, the project's own is the one found by name.

use crate::error::StyleError;
use crate::fills::pattern::{FillBody, FillId, FillKind, FillPattern};
use crate::fills::standard;
use crate::pens::PenTable;
use serde::{Deserialize, Serialize};

/// The first ID given to a pattern a project adds. IDs below it are the standard set's.
pub const FIRST_USER_FILL_ID: u32 = 1000;

/// The version of the stored form this crate writes. A reader never stops reading an old one.
pub const FILL_FORMAT_VERSION: u32 = 1;

/// The most patterns a project may add.
pub const MOST_OWN_PATTERNS: usize = 4096;

/// The table of fill patterns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FillPatternTable {
    own: Vec<FillPattern>,
    next_id: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    format: u32,
    next_id: u32,
    patterns: Vec<FillPattern>,
}

impl Default for FillPatternTable {
    fn default() -> Self {
        Self::built_in()
    }
}

impl FillPatternTable {
    /// The table with only the standard set.
    #[must_use]
    pub fn built_in() -> Self {
        Self {
            own: Vec::new(),
            next_id: FIRST_USER_FILL_ID,
        }
    }

    /// Our default metric table: the standard set.
    #[must_use]
    pub fn default_metric() -> Self {
        Self::built_in()
    }

    /// Every pattern, the standard set first, then the project's own, each in ID order.
    pub fn iter(&self) -> impl Iterator<Item = &FillPattern> {
        standard::patterns().iter().chain(self.own.iter())
    }

    /// Every pattern, in the order of [`FillPatternTable::iter`].
    #[must_use]
    pub fn patterns(&self) -> Vec<&FillPattern> {
        self.iter().collect()
    }

    /// The project's own patterns.
    #[must_use]
    pub fn own(&self) -> &[FillPattern] {
        &self.own
    }

    /// The pattern with this ID.
    #[must_use]
    pub fn get(&self, id: FillId) -> Option<&FillPattern> {
        self.iter().find(|pattern| pattern.id == id)
    }

    /// The pattern with this name. A project's own is found before a standard one of the same name
    /// (see the module header).
    #[must_use]
    pub fn by_name(&self, name: &str) -> Option<&FillPattern> {
        self.own
            .iter()
            .find(|pattern| pattern.name == name)
            .or_else(|| {
                standard::patterns()
                    .iter()
                    .find(|pattern| pattern.name == name)
            })
    }

    /// The names of the patterns of one kind, in order of name.
    #[must_use]
    pub fn names(&self, kind: FillKind) -> Vec<&str> {
        let mut names: Vec<&str> = self
            .iter()
            .filter(|pattern| pattern.kind() == kind)
            .map(|pattern| pattern.name.as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Checks the table against the project's pens: the standard set was read whole (a file left
    /// out when the program started is refused here, with why, never dropped silently), and every
    /// pattern prints with a pen the pens have. Call it where the table is put with the pens it
    /// prints with ([`FillPattern::check`] alone knows only that a pen is not zero).
    ///
    /// # Errors
    /// [`StyleError::BadStandardFills`] naming each standard file that could not be read, or
    /// [`StyleError::NoSuchFillPen`] naming the first pattern whose pen the pens do not have.
    pub fn check(&self, pens: &PenTable) -> Result<(), StyleError> {
        let failures = standard::failures();
        if !failures.is_empty() {
            return Err(StyleError::BadStandardFills(failures.join("; ")));
        }
        for pattern in self.iter() {
            if pens.pen(pattern.pen).is_none() {
                return Err(StyleError::NoSuchFillPen {
                    name: pattern.name.clone(),
                    pen: pattern.pen,
                });
            }
        }
        Ok(())
    }

    /// The ID the next added pattern will get.
    #[must_use]
    pub fn next_id(&self) -> FillId {
        FillId(self.next_id)
    }

    fn name_taken(&self, name: &str, except: Option<FillId>) -> bool {
        self.iter()
            .any(|pattern| pattern.name == name && Some(pattern.id) != except)
    }

    /// This table with a new pattern of the project's own added, and its ID.
    ///
    /// # Errors
    /// A [`StyleError`] when the name is bad or used, the pen is zero, a family is refused, there
    /// are too many patterns, or no more IDs are left. The table itself is unchanged.
    pub fn with_pattern(
        &self,
        name: &str,
        pen: u16,
        body: FillBody,
    ) -> Result<(Self, FillId), StyleError> {
        if self.own.len() >= MOST_OWN_PATTERNS {
            return Err(StyleError::TooManyPatterns);
        }
        let id = FillId(self.next_id);
        let pattern = FillPattern {
            id,
            name: name.to_owned(),
            pen,
            body,
        };
        pattern.check()?;
        if self.name_taken(name, None) {
            return Err(StyleError::DuplicateName);
        }
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or(StyleError::IdsExhausted)?;
        let mut own = self.own.clone();
        own.push(pattern);
        Ok((Self { own, next_id }, id))
    }

    /// This table with the project's own pattern `id` given a new name, pen and families. Its ID
    /// stays, and so does its kind.
    ///
    /// # Errors
    /// [`StyleError::BuiltIn`] for a standard pattern, [`StyleError::NoSuchFill`] for no pattern,
    /// [`StyleError::FillKindChanged`] when the families are of the other kind, and what
    /// [`FillPatternTable::with_pattern`] refuses about the values.
    pub fn with_changed(
        &self,
        id: FillId,
        name: &str,
        pen: u16,
        body: FillBody,
    ) -> Result<Self, StyleError> {
        let found = self.own_index(id)?;
        let old = self
            .own
            .get(found)
            .ok_or(StyleError::NoSuchFill { id: id.0 })?;
        let pattern = FillPattern {
            id,
            name: name.to_owned(),
            pen,
            body,
        };
        if pattern.kind() != old.kind() {
            return Err(StyleError::FillKindChanged);
        }
        pattern.check()?;
        if self.name_taken(name, Some(id)) {
            return Err(StyleError::DuplicateName);
        }
        let mut own = self.own.clone();
        if let Some(slot) = own.get_mut(found) {
            *slot = pattern;
        }
        Ok(Self {
            own,
            next_id: self.next_id,
        })
    }

    /// This table without the project's own pattern `id`.
    ///
    /// # Errors
    /// [`StyleError::BuiltIn`] for a standard pattern, [`StyleError::NoSuchFill`] for no pattern.
    pub fn without_pattern(&self, id: FillId) -> Result<Self, StyleError> {
        let found = self.own_index(id)?;
        let mut own = self.own.clone();
        own.remove(found);
        Ok(Self {
            own,
            next_id: self.next_id,
        })
    }

    fn own_index(&self, id: FillId) -> Result<usize, StyleError> {
        if id.0 < FIRST_USER_FILL_ID {
            return if self.get(id).is_some() {
                Err(StyleError::BuiltIn { id: id.0 })
            } else {
                Err(StyleError::NoSuchFill { id: id.0 })
            };
        }
        self.own
            .iter()
            .position(|pattern| pattern.id == id)
            .ok_or(StyleError::NoSuchFill { id: id.0 })
    }

    /// The stored bytes: the same table always gives the same bytes.
    ///
    /// # Errors
    /// [`StyleError::Format`] if the writer fails, which it does not for these types.
    pub fn to_bytes(&self) -> Result<Vec<u8>, StyleError> {
        serde_json::to_vec(&Stored {
            format: FILL_FORMAT_VERSION,
            next_id: self.next_id,
            patterns: self.own.clone(),
        })
        .map_err(|why| StyleError::Format(why.to_string()))
    }

    /// Reads stored bytes, checking every rule on the way in.
    ///
    /// # Errors
    /// [`StyleError::Format`] for anything that is not valid JSON of this shape or breaks a rule,
    /// [`StyleError::Version`] for a version other than 1, and [`StyleError::NotCanonical`] for
    /// valid data spelt another way.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, StyleError> {
        let stored: Stored =
            serde_json::from_slice(bytes).map_err(|why| StyleError::Format(why.to_string()))?;
        if stored.format != FILL_FORMAT_VERSION {
            return Err(StyleError::Version {
                found: stored.format,
            });
        }
        if stored.patterns.len() > MOST_OWN_PATTERNS {
            return Err(StyleError::TooManyPatterns);
        }
        let mut last = FIRST_USER_FILL_ID.saturating_sub(1);
        let mut names: Vec<&str> = Vec::new();
        for pattern in &stored.patterns {
            if pattern.id.0 <= last {
                return Err(StyleError::PatternsNotAscending);
            }
            last = pattern.id.0;
            if names.contains(&pattern.name.as_str()) {
                return Err(StyleError::DuplicateName);
            }
            names.push(&pattern.name);
        }
        if stored.next_id <= last || stored.next_id < FIRST_USER_FILL_ID {
            return Err(StyleError::PatternsNotAscending);
        }
        let table = Self {
            own: stored.patterns,
            next_id: stored.next_id,
        };
        if table.to_bytes()?.as_slice() != bytes {
            return Err(StyleError::NotCanonical);
        }
        Ok(table)
    }
}
