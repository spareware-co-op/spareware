# Sites, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) whose element record and recipe a site uses unchanged and the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses. **We may stop writing an old version. We never stop reading it.** [`src/points.rs`](src/points.rs), [`src/cells.rs`](src/cells.rs) and [`src/site.rs`](src/site.rs) are the reader library; the decisions behind it are in [the site note](../../notes/CON-A17-F1-P1-site.md).

## A site is kept a cell at a time

A site is three kinds of element record, so a site of any size changes, builds and draws a cell at a time:

- **the site's own record**, its settings and what every tile needs to know of all its points;
- **one record of points for each cell of its grid that holds a point**;
- **one tile for each cell its ground reaches into**, the site's only records with a shape.

Its grid is of square cells `cell` across (10 m to 300 m; a new site takes 50 m) from the origin: cell `[i, j]` is the square from `x = i·cell`, `y = j·cell` to `x = (i+1)·cell`, `y = (j+1)·cell`, and a point on a cell's left or bottom side is in that cell. **Every elevation is from the project's zero**, never from a level: moving or renaming a level never moves the ground, and every record of a site has `level` `0`, `placement` `{"x":0,"y":0,"z":0}` and `references` `[]`. Every record of a site has the site's name.

| Record | `id` | `kind` | `recipe` (`owner` `construct`, `schema` 1, `op_version` 1) | `props` |
| --- | --- | --- | --- | --- |
| The site | Its own, at most 46 characters | `site` | `op` `site`, the arguments below | `{}` |
| A cell's points | `<site>.p.<i>_<j>` | `site.points` | `op` `site.points`, `{"cell":[i,j],"points":<points>,"site":<site ID>}` | `{}` |
| A tile | `<site>.t.<i>_<j>` | `site.tile` | `op` `site.tile`, `{"cell":[i,j],"site":<site ID>}` | `@category` `3000` |

### The site's own record

| Argument | Value |
| --- | --- |
| `cell` | Its cells' size, a length in construct-params' stored spelling (`length:q0:<steps>`, 6,400 steps to the millimetre), from 10 m to 300 m |
| `thickness` | How far its solid reaches below its lowest point: above 0 and at most 1 km. A new site takes 1 m |
| `material` | The material's permanent ID ([construct-materials](../construct-materials/src/material.rs)). A new site takes `earth-average` |
| `contours` | The contour rule `{"interval":<length>,"major":<count>}`: a contour at every whole multiple of the interval (1 mm to 1 km) from the zero, every `major`-th of them (1 to 100), counted from the zero, a major contour. A new site takes `{"interval":"length:q0:6400000","major":5}` |
| `outline` | The convex hull of all its points in plan, anticlockwise from the least point (by `x`, then `y`), each corner `[x, y, z]` in grid steps; every point on the hull's edges is a corner |
| `low`, `high` | The lowest and highest elevations of its points |
| `held` | The cells that hold at least one point, each `[i, j]`, by `i`, then `j`: a tile never reads a cell that holds none |

`outline`, `low`, `high` and `held` are what its points give; a command that changes the points keeps them in step. At most 1,000 contour elevations over the site's rise, and its bottom (`low` less `thickness`) within 20 km of the zero.

### A cell's points

`points` is the points of that cell, at least one and at most 10,000, each `[x, y, z]`: `x` and `y` whole grid steps within construct-solver's reach (2^40 - 1 either way), `z` its elevation in grid steps within 20 km of the zero, ordered by `x`, then `y`, no two at one place in plan. A cell with no points has no record.

### A tile

A tile names its site and its cell and nothing else, so its record changes only when the tile comes or goes: a cell has a tile when the site's outline reaches into it, at most 16,384 tiles a site.

### An example

Three points in the cell at the origin: one at the origin at 0, one 10 m along `x` at 500 mm, one 10 m along `y` at 1 m.

```json
{"id":"S-1","document":"doc","kind":"site","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site","op_version":1,"args":{"cell":"length:q0:320000000","contours":{"interval":"length:q0:6400000","major":5},"held":[[0,0]],"high":"length:q0:6400000","low":"length:q0:0","material":"earth-average","outline":[[0,0,0],[64000000,0,3200000],[0,64000000,6400000]],"thickness":"length:q0:6400000"}},"props":{},"references":[]}
{"id":"S-1.p.0_0","document":"doc","kind":"site.points","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.points","op_version":1,"args":{"cell":[0,0],"points":[[0,0,0],[0,64000000,6400000],[64000000,0,3200000]],"site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.t.0_0","document":"doc","kind":"site.tile","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.tile","op_version":1,"args":{"cell":[0,0],"site":"S-1"}},"props":{"@category":"3000"},"references":[]}
```

A recipe that breaks a rule is refused, never repaired: exactly the arguments above, each in its one spelling, with no other field; the op version one this reader knows; a cell's record holding a point outside its cell, or naming another site or cell than its ID; a site whose `held` leaves out the cell of a corner of its outline, or names a cell its outline does not reach. Writing what was read gives the same bytes. Nothing worked out from the points (the ground's triangles, its solid, its contours) is stored.

## What is worked out, not stored

**The ground** is the Delaunay triangulation of all the site's points in plan, over their convex hull. Where four points stand on one circle (a survey's square grid is made of such fours) either diagonal is Delaunay; the one taken is the lower where the two cross in plan, each end at its elevation, and where the four are on one plane, the one through the least of the four (by `x`, then `y`). So the same points give the same ground, triangle for triangle, in any order and wherever they stand.

**A tile's ground** is the site's ground cut to its cell, worked from the points of the cells near it that hold points: as many of them as the triangles meeting the cell need to be sure no other point stands in any of their circles, so it is the whole site's ground cut there. A triangle wholly in a cell is in its tile as it is; where an edge of the ground or the site's outline crosses a cell's side, the two tiles either side put the same corner there, at a whole grid step.

**A tile's solid** is its ground, its sides upright, its bottom flat at the site's bottom (`low` less `thickness`, the same under every tile).

**A contour** at elevation `k` is the edge between the ground below `k` and the ground at or above it, running with the higher ground on its left: open from the outline to the outline, or closed round a hill (anticlockwise) or a hollow (clockwise). None runs along the outline, nor at a ridge or a single point at exactly `k`. A tile holds the site's contours cut at its cell, their points rounded once to the nearest grid step for drawing only.

These are what construct-regen's builder is given for a tile in the filled recipe: `faces` (each triangle `[[x,y,z],[x,y,z],[x,y,z]]` in grid steps), `outline` (the tile's), `bottom` (in grid steps), `material`, `contours` (each `{"closed":<bool>,"elevation":<steps>,"major":<bool>,"points":[[x,y], ...]}`) and `reads` (the site's record and every cell's points record it was worked from, missing ones too). The filled recipe is never stored and is not part of this format.
