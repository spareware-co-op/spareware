//! A person's own closed outline (`outline`, its corners in order, either way round, anywhere).
//! It is kept as it is used: anticlockwise, and moved so its box's middle is the origin; between 3
//! and `MOST_CORNERS` corners, a simple polygon of some area, reaching no more than `MOST_SIZE`
//! from where it was drawn, its box's width and depth halving on the grid. A corner on a straight
//! line through its neighbours stays in the kept outline and is left out of the rings
//! (`Drawn::solid`).

use crate::error::ProfileError;
use crate::kind::{Drawn, Field, Given, Kind, MOST_SIZE, Size, add, corners, sub};
use crate::ring::{self, Steps};
use construct_params::Length;

/// Its sizes.
const FIELDS: &[Field] = &[Field::corners("outline")];

/// A person's own outline.
pub(crate) struct Own;

impl Kind for Own {
    fn word(&self) -> &'static str {
        "own"
    }

    fn name(&self) -> &'static str {
        "Own outline"
    }

    fn fields(&self) -> &'static [Field] {
        FIELDS
    }

    fn draw(&self, sizes: &[Size]) -> Result<Drawn, ProfileError> {
        let settled = settle(corners(FIELDS, sizes)?)?;
        let kept = settled
            .iter()
            .map(|&[u, v]| [Length::from_steps(u), Length::from_steps(v)])
            .collect();
        Ok(Drawn::solid(&settled)?.keeping(vec![Size::Corners(kept)]))
    }
}

/// The ring checked and settled as the module header says.
fn settle(mut ring: Vec<Steps>) -> Result<Vec<Steps>, ProfileError> {
    let (mut low, mut high) = ([i64::MAX; 2], [i64::MIN; 2]);
    for p in &ring {
        for axis in 0..2 {
            let c = p.get(axis).copied().ok_or(ProfileError::OutOfRange)?;
            if let (Some(l), Some(h)) = (low.get_mut(axis), high.get_mut(axis)) {
                *l = (*l).min(c);
                *h = (*h).max(c);
            }
        }
    }
    let mut middle = [0_i64; 2];
    for (axis, what) in ["outline's width", "outline's depth"]
        .into_iter()
        .enumerate()
    {
        let (Some(&l), Some(&h)) = (low.get(axis), high.get(axis)) else {
            return Err(ProfileError::OutOfRange);
        };
        // A coordinate past MOST_SIZE either way is refused before the box is worked out, so the
        // difference stays far inside 64 bits.
        for c in [l, h] {
            let size = Length::from_steps(c.checked_abs().ok_or(ProfileError::OutOfRange)?);
            if size > MOST_SIZE {
                return Err(ProfileError::TooLarge {
                    what: "outline's reach from its origin".to_owned(),
                    value: size,
                    most: MOST_SIZE,
                });
            }
        }
        let half = Given::new(what, Length::from_steps(sub(h, l)?)).half()?;
        if let Some(m) = middle.get_mut(axis) {
            *m = add(l, half)?;
        }
    }
    if let Some(why) = ring::not_simple(&ring) {
        return Err(ProfileError::BadOutline(why));
    }
    let twice = ring::twice_area(&ring).ok_or(ProfileError::OutOfRange)?;
    if twice < 0 {
        ring.reverse();
    }
    let [mu, mv] = middle;
    ring.iter()
        .map(|&[u, v]| Ok([sub(u, mu)?, sub(v, mv)?]))
        .collect()
}
