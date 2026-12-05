# Sites, version 1

A published format under [EXTENDING.md](../../../../EXTENDING.md), section 3, read with the [cloud format](../construct-model/FORMAT.md) whose element record and recipe a site uses unchanged and the [parameter values](../construct-params/FORMAT.md) whose length spelling it uses. **We may stop writing an old version. We never stop reading it.** [`src/points.rs`](src/points.rs) and [`src/site.rs`](src/site.rs) are the reader library; the decisions behind it are in [the site note](../../notes/CON-A17-F1-P1-site.md).

## A site

A site is an element record like any other, of the topography category:

| Field | On a site record |
| --- | --- |
| `kind` | `site` |
| `level`, `placement`, `references` | `0`, `{"x":0,"y":0,"z":0}`, `[]`: the points are where the ground is, and a site is tied to no level |
| `recipe` | `{"owner":"construct","schema":1,"op":"site","op_version":1,"args":{"contours":<rule>,"material":<ID>,"points":<points>,"thickness":<length>}}` |
| `props` | `@category` `3000` |

**Its elevations are from the project's zero**, never from a level: moving or renaming a level never moves the ground.

| Argument | Value |
| --- | --- |
| `points` | The points, in the order they were made, each `{"at":[x,y],"elevation":<length>,"id":<ID>}`: `x` and `y` whole grid steps (6,400 to the millimetre) within construct-solver's reach (2^40 - 1 either way), the elevation a length in construct-params' stored spelling (`length:q0:<steps>`) within 20 km of the zero, the ID a permanent ID unique among the points. No two points at one place in plan; at most 2,000 points |
| `thickness` | How far the solid reaches below the lowest point: a length above 0 and at most 1 km. A new site takes 1 m |
| `material` | The material's permanent ID ([construct-materials](../construct-materials/src/material.rs)). A new site takes `earth-average` |
| `contours` | The contour rule `{"interval":<length>,"major":<count>}`: a contour at every whole multiple of the interval (1 mm to 1 km) from the zero, every `major`-th of them (1 to 100), counted from the zero, a major contour. A new site takes `{"interval":"length:q0:6400000","major":5}` |

```json
{"owner":"construct","schema":1,"op":"site","op_version":1,"args":{"contours":{"interval":"length:q0:6400000","major":5},"material":"earth-average","points":[{"at":[0,0],"elevation":"length:q0:0","id":"p1"},{"at":[64000000,0],"elevation":"length:q0:3200000","id":"p2"},{"at":[0,64000000],"elevation":"length:q0:6400000","id":"p3"}],"thickness":"length:q0:6400000"}}
```

A recipe that breaks a rule is refused, never repaired: exactly the four arguments above, each in its one spelling, with no other field; the op version one this reader knows. Writing what was read gives the same bytes. Nothing worked out from the points (the ground's triangles, its outline, its bottom, its contours) is stored: each is worked out again from the recipe whenever it is needed, the same on every machine.

## What is worked out, not stored

**The ground** is the Delaunay triangulation of the points in plan, over their convex hull. Where four points stand on one circle (a survey's square grid is made of such fours) either diagonal is Delaunay; the one taken is the lower where the two cross in plan, each end at its elevation, and where the four are on one plane, the one through the least of the four (by `x`, then `y`). So the same points give the same ground, triangle for triangle, in any order and wherever they stand.

**The solid** is the ground's triangles over the outline, its sides upright, and its bottom flat at the lowest point's elevation less the thickness.

**A contour** at elevation `k` is the edge between the ground below `k` and the ground at or above it, running with the higher ground on its left: open from the outline to the outline, or closed round a hill (anticlockwise) or a hollow (clockwise). None runs along the outline, nor at a ridge or a single point at exactly `k`. Its points are rounded once to the nearest grid step, a half to the even step, for drawing only. At most 1,000 elevations a site.

These are what construct-regen's builder is given in the filled recipe (`faces`, `outline`, `bottom`, `material`, and the contour lines under `contours`); the filled recipe is never stored and is not part of this format.
