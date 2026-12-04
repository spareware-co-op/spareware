# Profiles, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses and [construct-model's FORMAT.md](../construct-model/FORMAT.md) ("Profiles") for the record and the commands. **We may stop writing an old version. We never stop reading it.** [`src/stored.rs`](src/stored.rs) and [`src/record.rs`](src/record.rs) are the reader library; the decisions behind it are in [note CON-A4-F6-P1](../../notes/CON-A4-F6-P1-member-profiles.md).

Every length below is in construct-params' stored spelling, `length:q0:<steps>` (steps of the length grid, 6,400 to the millimetre; `length:q0:320000` is 50 mm).

## A profile's text

Compact JSON, no spaces, the fields in exactly this order: `{"version":1,"profile":<shape>}`. A shape is its word under `shape`, then its sizes in the order the table gives:

| `shape` | Sizes | What it is |
| --- | --- | --- |
| `rectangle` | `width`, `depth` | A solid rectangle, `width` along `u` by `depth` along `v` |
| `circle` | `diameter` | A solid round |
| `angle` | `width`, `depth`, `thickness` | Two legs of one thickness at a right angle, along the box's low `v` side and up its low `u` side |
| `tee` | `width`, `depth`, `flange`, `web` | A flange `width` long across the box's high `v` side and a web centred on `u` below it, the whole `depth` deep |
| `i` | `width`, `depth`, `flange`, `web` | A flange across each of the box's low and high `v` sides, joined by a web centred on `u` |
| `box` | `width`, `depth`, `wall` | A hollow rectangle, its walls `wall` thick all round |
| `own` | `outline` | A person's own closed outline: `[[<u>,<v>]...]`, its corners |
| `corner-angle` | `width`, `depth`, `thickness` | Two legs of one thickness along the box's high `v` side and down its high `u` side, meeting at the outside corner |
| `corner-v` | `size`, `thickness` | Two legs `size` long and `thickness` thick at the outside corner, each end cut square to the corner's bisector |
| `corner-trapezoid` | `size`, `cut` | The box `size` square, its outside corner cut back `cut` along each side and its inside half cut away along the diagonal |
| `corner-round` | `radius` | A quarter disc about the box's low `u`, low `v` corner, its arc round the outside corner |

Each shape is read by its own file in the reader library ([`src/kinds/`](src/kinds), listed in `src/kinds/mod.rs`), which says its word, its sizes in order and how it is drawn: a new shape is a new row in this table, a new file there and its line in that list.

```json
{"version":1,"profile":{"shape":"rectangle","width":"length:q0:320000","depth":"length:q0:960000"}}
```

**The frame.** `u` across the member one way and `v` the other, both through the middle of the profile's box (the box round its outline): a profile is placed by its box, as a rectangle of the same width (along `u`) and depth (along `v`) would be. A mullion's `u` runs along the face it stands on and its `v` across the wall, toward its exterior.

**Corner profiles** are drawn for a member that ends at the corner on its high `u` side, the corner turning toward low `v`: the outside corner is the box's high `u`, high `v` corner, and the faces that meet the two members are its low `u` and low `v` sides. At a member's other end the outline is mirrored in `u`.

**A person's own outline** is kept as it is used: anticlockwise, and moved so its box's middle is the origin. A profile made from corners given either way round, anywhere, is stored so. A corner on a straight line through its neighbours stays in the text as it was given and is left out of the outline a member is built from (it changes nothing, and the kernel's interface does not promise to take it).

## Rules a reader checks

A text that breaks one is refused, never repaired: it is the JSON above with no other field, spacing or order; the version is one this reader knows; every size is a stored length; every size is at least 1 mm and at most 2 m, and a size the outline halves (a width, a depth, a diameter, a web, a corner profile's size or a quarter round's radius) is an even number of steps; every part is at least 1 mm across, measured square to its faces (an angle's legs each standing at least 1 mm past the other, a tee's web at least 1 mm below its flange and its flange standing at least 1 mm past the web on each side, an I's flanges leaving at least 1 mm of web between them and each standing at least 1 mm past the web on each side, a box's walls leaving at least 1 mm of hollow each way, a corner V's legs leaving inside faces at least 1 mm long, and a corner trapezoid's outside and inside faces at least 1 mm apart: `size` less `cut` at least 9,051 steps, the first whole number of steps whose part is 1 mm thick across the diagonal); a person's outline has 3 to 256 corners, reaches no more than 2 m from the origin, is a simple polygon of some area whose box's width and depth are even numbers of steps, and is kept as above. Writing what was read gives the same bytes.

## A profile in a document

A record of kind `profile`: its element ID the profile's ID, its name the profile's name, at level `0` and placement `{0,0,0}` with no references, recipe `construct` / `profile` with no arguments, and its text in `props` under `@profile.shape`. It has no shape of its own. A reader refuses a record of that kind that differs in any of these.

## A member's recipe

A member made from profiles names them by ID in its own data (a curtain wall type's mullion slot, [construct-curtain's format](../construct-curtain/FORMAT.md), version 3). Before it is built its recipe is handed the argument `profiles`: an object from each ID it names to that profile's text, or `null` for one the document does not hold. It is derived and never stored.

## What is not stored

A profile's outline (its rings, its holes, the convex pieces that cover it), its box and its area are worked out from the text each time and never stored. A round profile's outline is a polygon of 48 corners, each the nearest step to its circle, until the engine extrudes an arc (the interim register's row): the text holds the diameter or the radius, never the corners, so nothing stored changes then.

## Later versions

A person's own outline with holes, and a corner profile for a corner other than a right angle, will be new versions here, read beside version 1 for ever.
