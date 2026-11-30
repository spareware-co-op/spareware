# CON-A2-F3-P1: Areas and volumes count half steps

**Status, 29 Nov 2026:** Decided and built (piece A103). construct-params' `Area` counts half square grid steps and `Volume` half cubic grid steps, so the area of every polygon whose corners are grid points is exact, and so is that area times a whole length. No floor, room, roof, wall piece, opening outline or door face is refused for its area any more, and nothing is rounded to fit. It extends [note CON-A2-F3-P1, stored units](CON-A2-F3-P1-stored-units.md), and does not change what it decided for lengths.

## The question

A length is a whole number of the kernel's grid steps (1/6,400 mm). An area was a whole number of square steps. But the shoelace sum gives twice a polygon's area, and twice the area is always whole while the area itself need not be: a triangle of one step by one step is half a square step. A floor, room or roof whose corners leave half a square step had no exact value, so it was refused (`AreaNotExact`, "the floor's area falls between two square steps of the length unit"). Corners on whole millimetres never leave a half; real models, whose corners are wherever their author's geometry put them (a corner at 1234.5678125 mm is a whole number of steps), meet it all the time: rebuilding one real model, about a third of its floors were refused, each for less than 0.00000002 mm². A person would never accept that.

## The decision

- Keep it exact; never round. An `Area` is a whole number of half square steps (`i128`), a `Volume` a whole number of half cubic steps. Nothing coarser is exact for every grid polygon, and nothing finer comes from grid corners, so one count is enough. Half square steps times whole steps are half cubic steps, so a floor's, room's or roof layer's volume (area times thickness or height) is exact too.
- Every value stored before reads the same and writes the same bytes. A whole area or volume is written as it always was (`area:q0:235929600000000`); a half ends in `.5` (`area:q0:12.5`, `-0.5` for minus half a step), its one spelling. Version 1's whole millimetres read as before. The one cost: the count holds 2^126 steps either way, half of what whole steps held; a value past that, about 2 x 10^24 m² or 3 x 10^17 m³, which the kernel's grid (2^40 steps across) cannot make, is no longer a stored value.
- The API makes every caller choose: `Area::from_half_square_steps` takes a shoelace sum as it is; `from_square_steps(i64)` and `checked_from_square_steps(i128)` take whole steps; `half_square_steps()` gives the exact count and `whole_square_steps()` the whole steps when there are no halves. The old `square_steps()` and `cubic_steps()` are gone, so no caller can read a half as a whole by mistake. The same for `Volume`.
- Where a value is rounded on purpose it is rounded as before, and a value an area or a volume can hold exactly is kept:
  - Formulas: an answer exactly halfway between two square or cubic steps is kept (`W * H / 2` of a triangle on the grid; a copy of a stored half); every other answer rounds to the nearest whole square or cubic step, a half to the even one, as before, so no answer that was not a tie moves.
  - A sloped floor's top face and a roof's slope area (the plan area times a square root): exact when that is a whole number of half square steps, otherwise the nearest whole square step as before; for a whole plan area away from a tie the answer is unchanged.
  - Typed text: an area or volume is read exactly when it is a whole number of half steps, and refused otherwise, naming the nearest half steps either side.
  - Display: a shown value is rounded to its format's places as before, so the page shows a floor of 12.5 m² and half a square step as `12.50 m²`; every place a format may show is still a whole number of square steps, so what is shown reads back.
  - Mass: grams from half cubic steps over half cubic steps per cubic metre, the same fraction as before, so every mass is unchanged.

## What is still refused, and why

- A slab edge's volume (construct-slabs, the prismatoid rule) is twelve times a whole number over twelve: held when it is a whole number of half cubic steps, refused (`EdgeVolumeNotExact`) when it falls between two. A third or a sixth of a cubic step needs a finer count than halves; no rebuilt model has met it.
- A room corner where two slanted wall faces cross off the grid (`OffGrid`) and a solved roof piece folded by rounding (`NotExact`) are corners, not areas: unchanged.

## Why

- Exact, as every stored value is (note CON-A2-F3-P1): a record is named by the hash of its bytes, so a value must print one way everywhere, and a whole number of half steps does.
- No stored byte moves: the half needs a spelling no value written before has, so the change is read by every record as it stands; nothing is migrated.
- The compiler finds every caller: the accessors that read whole steps changed name, so each crate that used one says which it means.
