# Sites, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) whose element record and recipe a site uses unchanged and the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses. **We may stop writing an old version. We never stop reading it.** [`src/points.rs`](src/points.rs), [`src/cells.rs`](src/cells.rs), [`src/blocks.rs`](src/blocks.rs), [`src/site.rs`](src/site.rs) and [`src/subdivision.rs`](src/subdivision.rs) are the reader library; the decisions behind it are in [the site note](../../notes/CON-A17-F1-P1-site.md).

## A site is kept a cell at a time

A site is nine kinds of element record, so a site of any size changes, builds and draws a cell at a time, and no record that every tile reads changes when a point or a sub-division does:

- **the site's own record**, its settings and its lowest elevation, which every tile reads;
- **its outline**, which only a tile near the site's edge reads;
- **its summary**, its highest elevation and the blocks holding points, which only a tile that must look over a wide stretch of ground for points reads;
- **one record of marks for each block of 4 by 4 cells the outline reaches**, saying which of its cells hold points and how the outline reaches each;
- **one record of points for each cell of its grid that holds a point or that a breakline's segment meets**;
- **one tile for each cell its ground reaches into**, the site's only records with a shape;
- **one record for each of its sub-divisions**, a path, a lawn or a bed: an outline on its ground with a material of its own, which only the tiles near it read;
- **one list for each block of 4 by 4 cells a sub-division reaches**, naming the sub-divisions there, which the tiles over that block read;
- **its listing**, the blocks that have a list, which only a tile with a triangle over many blocks reads.

Its grid is of square cells `cell` across (10 m to 300 m; a new site takes 50 m) from the origin: cell `[i, j]` is the square from `x = i·cell`, `y = j·cell` to `x = (i+1)·cell`, `y = (j+1)·cell`, and a point on a cell's left or bottom side is in that cell. Block `[i, j]` is the 4 by 4 cells from cell `[4i, 4j]` to cell `[4i+3, 4j+3]`. **Every elevation is from the project's zero**, never from a level: moving or renaming a level never moves the ground, and every record of a site has `level` `0`, `placement` `{"x":0,"y":0,"z":0}` and `references` `[]`. Every record of a site has the site's name, but a sub-division's, which has its own.

| Record | `id` | `kind` | `recipe` (`owner` `construct`, `schema` 1, `op_version` 1) | `props` |
| --- | --- | --- | --- | --- |
| The site | Its own, at most 46 characters | `site` | `op` `site`, the arguments below | `{}` |
| Its outline | `<site>.o` | `site.outline` | `op` `site.outline`, `{"outline":<corners>,"site":<site ID>}` | `{}` |
| Its summary | `<site>.s` | `site.summary` | `op` `site.summary`, `{"held":<blocks>,"high":<length>,"site":<site ID>}` | `{}` |
| A block's marks | `<site>.b.<i>_<j>` | `site.block` | `op` `site.block`, `{"block":[i,j],"cells":<rows>,"site":<site ID>}` | `{}` |
| A cell's points | `<site>.p.<i>_<j>` | `site.points` | `op` `site.points`, `{"breaks":<segments>,"cell":[i,j],"points":<points>,"site":<site ID>}`, `breaks` only when it has a segment | `{}` |
| A tile | `<site>.t.<i>_<j>` | `site.tile` | `op` `site.tile`, `{"cell":[i,j],"site":<site ID>}` | `@category` `3000` |
| A sub-division | Its own | `site.subdivision` | `op` `site.subdivision`, `{"material":<material ID>,"rings":<rings>,"site":<site ID>}`, a pad's with `"elevation":<length>` | `{}` |
| A block's sub-divisions | `<site>.d.<i>_<j>` | `site.subdivisions` | `op` `site.subdivisions`, `{"block":[i,j],"site":<site ID>,"subdivisions":<IDs>}` | `{}` |
| Its listing | `<site>.d` | `site.subdivisions.listing` | `op` `site.subdivisions.listing`, `{"listed":<blocks>,"site":<site ID>}` | `{}` |

### The site's own record

| Argument | Value |
| --- | --- |
| `cell` | Its cells' size, a length in construct-params' stored spelling (`length:q0:<steps>`, 6,400 steps to the millimetre), from 10 m to 300 m |
| `thickness` | How far its solid reaches below its lowest point: above 0 and at most 1 km. A new site takes 1 m |
| `material` | The material's permanent ID ([construct-materials](../construct-materials/src/material.rs)). A new site takes `earth-average` |
| `contours` | The contour rule `{"interval":<length>,"major":<count>}`: a contour at every whole multiple of the interval (1 mm to 1 km) from the zero, every `major`-th of them (1 to 100), counted from the zero, a major contour. A new site takes `{"interval":"length:q0:6400000","major":5}` |
| `longest` | Only when set: the longest side a triangle of its ground may have, from 10 mm to 100 km; a longer triangle is not ground, so the ground's edge follows an irregular survey and a gap wider than it is a hole (note [CON-A17-F1-P4](../../notes/CON-A17-F1-P4-survey.md)). Left out, every side is kept, and a record written before it reads and writes the same bytes |
| `low` | The lowest elevation of its points, which with the thickness sets the flat bottom under every tile |
| `subdivided` | Only while the site has a sub-division: `true`. Left out otherwise, so a record written before sub-divisions reads and writes the same bytes, and a tile of a site with none reads no list of them |

### Its outline

`outline` is the convex hull of all its points in plan, anticlockwise from the least point (by `x`, then `y`), each corner `[x, y, z]` in grid steps; every point on the hull's edges is a corner.

### Its summary

`high` is the highest elevation of its points. `held` is the blocks that hold at least one point, each `[i, j]`, by `i`, then `j`: a tile never reads a cell in a block that holds none.

### A block's marks

`cells` is the block's four rows of cells from its least (`j` = `4j`, then up), each a text of four letters, one a cell from its least column (`i` = `4i`, then along): `.` the outline does not reach the cell; `e` the outline's edge meets the cell's square, edges included; `i` the cell's square lies inside the outline, clear of its edge; `E` and `I` the same as `e` and `i` for a cell holding points. A cell holding points is never `.`. A block whose every cell is `.` has no record.

### A cell's points

`points` is the points of that cell, at most 10,000, each `[x, y, z]`: `x` and `y` whole grid steps within construct-solver's reach (2^40 - 1 either way), `z` its elevation in grid steps within 20 km of the zero, ordered by `x`, then `y`, no two at one place in plan. It is empty only in a record with `breaks`. A cell with no points and no segment has no record.

`breaks` is the segments of the site's breaklines (note [CON-A17-F1-P4](../../notes/CON-A17-F1-P4-survey.md)) whose line in plan meets the cell's square, its sides included, at least one and at most 10,000, each `[[x, y, z], [x, y, z]]` in grid steps from one point of the site to another, the lesser end (by `x`, then `y`) first, ordered by their ends, none twice. No two segments of a site meet in plan other than at an end they share, and none passes over a point of the site that is not one of its ends. Left out when the cell has none, so a record written before breaklines reads and writes the same bytes. A cell a segment meets is marked `E` or `I` and its block is held, as a cell holding points is, so a tile reading the cells under a triangle's circle reads every segment that could cross it.

### A tile

A tile names its site and its cell and nothing else, so its record changes only when the tile comes or goes: a cell has a tile when the site's outline reaches into it, at most 131,072 tiles a site.

`low`, the outline, `high`, `held` and the marks are what its points give; a command that changes the points keeps them in step, and writes each only when it changes. At most 1,000 contour elevations over the site's rise, and its bottom (`low` less `thickness`) within 20 km of the zero.

### A sub-division

`rings` is its outline in plan, one or more rings, each `[[x, y], ...]` in whole grid steps within construct-solver's reach, anticlockwise from its least corner (by `x`, then `y`), the rings ordered by their least corners: at least three corners a ring, none twice, not all on one line; no two sides meet but neighbours, at the corner they share, and no two rings meet; at most 10,000 corners in all. The ground inside an odd number of its rings is its own, so a ring inside another is a hole and one inside a hole an island. `material` is the material of that ground ([construct-materials](../construct-materials/src/material.rs)). Its corners need not be points of the site, and the ground cuts it at the site's edge. Two sub-divisions of a site may share sides or corners but no ground. `elevation`, only on a pad: its elevation from the project's zero, in a length's stored spelling, within 20 km of the zero. A sub-division without one is ground of its material; one with one is a building pad.

### A block's sub-divisions

`subdivisions` is the IDs of the site's sub-divisions that reach the block, at least one and at most 4,096, in order. A sub-division reaches each block its outline's sides pass through, the eight round each of those, and every block inside its outline: at most 8,192 blocks. A block no sub-division reaches has no record.

### Its listing

`listed` is the blocks that have a list of sub-divisions, each `[i, j]`, by `i`, then `j`. A site with no sub-division has no listing.

### An example

Three points in the cell at the origin: one at the origin at 0, one 10 m along `x` at 500 mm, one 10 m along `y` at 1 m. The outline runs along the lines `x = 0` and `y = 0` between cells, so it meets the cells round the origin, one in each of four blocks.

```json
{"id":"S-1","document":"doc","kind":"site","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site","op_version":1,"args":{"cell":"length:q0:320000000","contours":{"interval":"length:q0:6400000","major":5},"low":"length:q0:0","material":"earth-average","thickness":"length:q0:6400000"}},"props":{},"references":[]}
{"id":"S-1.o","document":"doc","kind":"site.outline","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.outline","op_version":1,"args":{"outline":[[0,0,0],[64000000,0,3200000],[0,64000000,6400000]],"site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.s","document":"doc","kind":"site.summary","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.summary","op_version":1,"args":{"held":[[0,0]],"high":"length:q0:6400000","site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.b.-1_-1","document":"doc","kind":"site.block","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.block","op_version":1,"args":{"block":[-1,-1],"cells":["....","....","....","...e"],"site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.b.-1_0","document":"doc","kind":"site.block","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.block","op_version":1,"args":{"block":[-1,0],"cells":["...e","....","....","...."],"site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.b.0_-1","document":"doc","kind":"site.block","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.block","op_version":1,"args":{"block":[0,-1],"cells":["....","....","....","e..."],"site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.b.0_0","document":"doc","kind":"site.block","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.block","op_version":1,"args":{"block":[0,0],"cells":["E...","....","....","...."],"site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.p.0_0","document":"doc","kind":"site.points","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.points","op_version":1,"args":{"cell":[0,0],"points":[[0,0,0],[0,64000000,6400000],[64000000,0,3200000]],"site":"S-1"}},"props":{},"references":[]}
{"id":"S-1.t.0_0","document":"doc","kind":"site.tile","name":"Site","level":0,"placement":{"x":0,"y":0,"z":0},"recipe":{"owner":"construct","schema":1,"op":"site.tile","op_version":1,"args":{"cell":[0,0],"site":"S-1"}},"props":{"@category":"3000"},"references":[]}
```

A recipe that breaks a rule is refused, never repaired: exactly the arguments above, each in its one spelling, with no other field; the op version one this reader knows; a record naming another site, cell or block than its ID; a cell's record holding a point outside its cell, or a segment whose line does not meet its square; an outline that is not its own hull from its least corner, or encloses no ground; a sub-division's outline that breaks the rules above; a block's list of no sub-division or of more than 4,096; a site's mark other than `true`; a pad's elevation not in a length's stored spelling or more than 20 km from the zero; a block's marks with a cell holding points that the outline does not reach; a site whose lowest and highest elevations are past the limit, out of order, or do not hold its outline's corners. Writing what was read gives the same bytes. Nothing worked out from the points (the ground's triangles, its solid, its contours) is stored.

## What is worked out, not stored

**The ground** is the Delaunay triangulation of all the site's points in plan, over their convex hull. Where four points stand on one circle (a survey's square grid is made of such fours) either diagonal is Delaunay; the one taken is the lower where the two cross in plan, each end at its elevation, and where the four are on one plane, the one through the least of the four (by `x`, then `y`). So the same points give the same ground, triangle for triangle, in any order and wherever they stand.

**A tile's ground** is the site's ground cut to its cell, worked from the marks of the blocks round it and the points of the cells near it that hold points: as many of them as the triangles meeting the cell need to be sure no other point stands in any of their circles, so it is the whole site's ground cut there. A tile whose cell and the eight round it are clear of the outline's edge needs neither the outline nor the summary; one near the edge reads the outline, and one that must look past the cells its blocks mark reads the summary to find which blocks hold points. A triangle wholly in a cell is in its tile as it is; where an edge of the ground or the site's outline crosses a cell's side, the two tiles either side put the same corner there, at a whole grid step.

**With a longest side kept**, a triangle of the ground with any side longer than `longest` in plan is not ground. Each tile decides from the triangles meeting its cell, so nothing else changes: a tile's ground is the kept triangles cut to its cell, and where a kept triangle meets one that is not, the edge between them is the ground's edge. A tile may then be several pieces, with holes, or none: its rings are the sides of its faces with no face across, joined round each piece (anticlockwise) and each hole (clockwise), each from its least corner, by their least corners. The site's outline stays its points' convex hull.

**A tile's solid** is its ground, its sides upright, its bottom flat at the site's bottom (`low` less `thickness`, the same under every tile but where a pad in it is deeper: a pad's elevation less `thickness`, when that is lower, is its tile's bottom, within 20 km of the zero). A tile of several pieces, or with a hole, is a solid for each piece, and where a piece's edge meets itself at a corner, each face at that corner is a solid of its own; a tile with no ground builds nothing. A tile with a sub-division's ground in it is built ground by ground, the site's own first, then each sub-division's in the order of `grounds`, each as above, of its own material. A pad's ground is flat at its elevation, each corner of its faces where it stands in plan at that height, so its solid has upright sides where it meets other ground.

**Cut and fill** under a pad are worked over each face of the tile in it from the face's corners as the site's ground has them: the ground above the pad's elevation over the face is cut, the space between the elevation and the ground below it filled. Over a face, the ground is the plane through its corners, so each is exact: with every corner on one side (or on the pad) that side's volume is the face's area times the mean of its corners' heights above (or below) the pad; otherwise the corner alone on its side cuts off a small triangle reaching `h1/(h1-h2)` and `h1/(h1-h3)` along its sides, whose volume is `area·h1³/(3(h1-h2)(h1-h3))`, and the other side's volume is that less the face's signed volume above the pad. Each is a fraction of cubic grid steps, kept exact and added up exactly.

**With breaklines**, the ground is the constrained Delaunay triangulation of the site's points with every segment kept as an edge of its triangles: no triangle lies across a segment, and away from them it is the Delaunay ground above, ties settled by the same rule, a segment never flipped. A tile reads the segments of the cells it reads; every segment that could cross a triangle meeting its cell, or hide a point from it, meets one of those cells, so a tile's ground is still the whole site's ground cut there. A segment's part in a cell is an edge of the tile's faces there.

**With sub-divisions**, a tile's ground is cut along every sub-division's outline before it is cut to its cell. The ground's edges and the outlines' sides are snap rounded together onto the grid: every corner and every crossing makes the grid step's square round it hot, and every edge or side passing through a hot square is bent through the grid point at its middle. Each triangle of the ground a bent side passes through is triangulated again over the bent sides, each new corner on the triangle's own plane, rounded to the nearest step (a half to even); a triangle no side passes through is kept as it is. A triangle is a sub-division's when its middle is inside an odd number of that sub-division's bent rings. A tile cuts the triangles meeting its cell and every triangle within two grid steps of them, which is as far as the rounding reaches, reading the lists of the blocks they meet (and the listing first, for a triangle over more than 64 blocks), so two tiles bend a shared edge alike and a tile's ground is still the whole site's ground cut there. A part bent outside the site's outline (by half a step at most) is left out. A triangle's longest side is decided on the ground's own triangle, and the contours are worked from the ground before it is cut.

**A contour** at elevation `k` is the edge between the ground below `k` and the ground at or above it, running with the higher ground on its left: open from the outline to the outline, or closed round a hill (anticlockwise) or a hollow (clockwise). None runs along the outline, nor at a ridge or a single point at exactly `k`. A tile holds the site's contours cut at its cell, their points rounded once to the nearest grid step for drawing only.

These are what construct-regen's builder is given for a tile in the filled recipe: `faces` (each triangle `[[x,y,z],[x,y,z],[x,y,z]]` in grid steps), `outline` (the tile's, when it is one ring running anticlockwise; otherwise `rings`, its rings, for the plan, and `square`, its cell's `[x0,y0,x1,y1]`), `bottom` (in grid steps), `material`, `contours` (each `{"closed":<bool>,"elevation":<steps>,"major":<bool>,"points":[[x,y], ...]}`) `breaks` (only when a segment meets the cell: each part of a segment in the cell that is a side of its faces, `[[x,y],[x,y]]` in grid steps, for the plan), `regions` and `grounds` (only when a sub-division's ground is in the tile: for each face the place in `grounds` of the sub-division whose ground it is, or `null` for the site's own; and each such sub-division `{"id":<ID>,"material":<material ID>}`, by ID, a pad's also `"elevation"` in grid steps and its `"cut"` and `"fill"` over the tile's faces in it, each an exact fraction of cubic grid steps written `"<n>/<d>"`, or `"<n>"` for a whole number) and `reads` (the site's record and every outline, summary, block, points, sub-division, list and listing record it was worked from, missing ones too). The filled recipe is never stored and is not part of this format.
