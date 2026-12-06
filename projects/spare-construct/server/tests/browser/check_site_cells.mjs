// What the page reads of a site's cells (app/tools/architecture/site-cells.js): the site and cell
// a tile's ID names, and whether a tile can be in the view, so the page loads the tiles it shows
// and not the thousands of a large site. No browser needed; the IDs' spelling is construct-site's
// (its FORMAT.md), and the server's own tests hold it to that.
//
//   node check_site_cells.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const { LEAST_CELL_MM, MOST_CELL_MM, inBox, pointsIdOf, reaches, tileOf } = await import(
  pathToFileURL(resolve(here, '../../../app/tools/architecture/site-cells.js')).href
);

// A tile's ID: its site (which may hold dots) and its cell, either side of the origin.
assert.deepEqual(tileOf('S-1.t.0_0'), { site: 'S-1', i: 0, j: 0 });
assert.deepEqual(tileOf('S-1.t.-3_12'), { site: 'S-1', i: -3, j: 12 });
assert.deepEqual(tileOf('a.t.b.t.1_2'), { site: 'a.t.b', i: 1, j: 2 });
for (const other of ['W-1', 'S-1', 'S-1.p.0_0', 'S-1.t.0', 'S-1.t.0_x', 'S-1.t.0_0.x']) assert.equal(tileOf(other), null, other);
assert.equal(pointsIdOf('S-1', -1, 2), 'S-1.p.-1_2');
assert.deepEqual([LEAST_CELL_MM, MOST_CELL_MM], [10_000, 300_000]);

// The plan's box: 2.5 m either side of the origin to 14.5 m and 10.5 m.
const plan = [-2500, -2500, 14500, 10500];
// 50 m cells: the cell at the origin and the three below and left of it reach the box, no other.
const at50 = (i, j) => inBox(`S-1.t.${i}_${j}`, plan, 50_000);
assert.deepEqual([at50(0, 0), at50(-1, 0), at50(0, -1), at50(-1, -1)], [true, true, true, true]);
assert.deepEqual([at50(1, 0), at50(0, 1), at50(-2, 0), at50(0, -2), at50(40, 40)], [false, false, false, false, false]);
// A side on the box's edge meets it: the cell from 0 to 50 m and a box from 50 m.
assert.equal(inBox('S-1.t.0_0', [50_000, 0, 60_000, 10], 50_000), true);
assert.equal(inBox('S-1.t.0_0', [50_001, 0, 60_000, 10], 50_000), false);
// Before the site's cell size is known, any size a site may have: 10 m cells put column 1 at 10 to
// 20 m, in the box; no size puts column 2 or column -2 there.
const any = (i, j) => inBox(`S-1.t.${i}_${j}`, plan);
assert.deepEqual([any(0, 0), any(1, 1), any(-1, -1)], [true, true, true]);
assert.deepEqual([any(2, 0), any(0, 2), any(-2, 0), any(0, -2)], [false, false, false, false]);
// A box 1 km out: column 3 reaches it in cells of 250 m to 300 m, column 101 in cells of 10 m to
// 10.069 m; column 2 would need more than 300 m, column 102 less than 10 m.
const far = [1_000_000, 0, 1_017_000, 13_000];
assert.deepEqual(
  [3, 101, 2, 102].map((i) => inBox(`S-1.t.${i}_0`, far)),
  [true, true, false, false],
);
// Not a tile: nothing to say.
assert.equal(inBox('W-1', plan, 50_000), undefined);
// The bounds alone: k·c ≤ hi and (k + 1)·c ≥ lo for some c from `from` to `to`.
assert.equal(reaches(0, -5, 5, 10, 10), true);
assert.equal(reaches(0, 1, 5, 0, 0), false);
assert.equal(reaches(-1, -5, 5, 10, 10), true);
assert.equal(reaches(-1, 1, 5, 10, 10), false);
assert.equal(reaches(-3, -25, -21, 10, 10), true);
assert.equal(reaches(-3, -19, -11, 10, 10), false);
console.log('check_site_cells: ok');
