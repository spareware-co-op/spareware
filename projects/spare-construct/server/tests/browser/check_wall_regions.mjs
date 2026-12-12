// What the page does to a wall type's regions in Edit Assembly's section preview
// (app/tools/architecture/wall-type-regions.js): the Sample Height and cut-off height as the other
// program moves them (read in its 2027 by its programming interface, 12 Dec 2026), and Split
// Region, Merge Regions and Assign Layers on the box's picture of the regions. No browser needed;
// construct-walls checks what OK sends, and its own tests hold the rules.
//
//   node check_wall_regions.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const R = await import(pathToFileURL(resolve(here, '../../../app/tools/architecture/wall-type-regions.js')).href);

// A type sent with nothing of its vertical structure is the plain type at the other program's 6000,
// its cut-off at half; what the listing sends is read back as it was sent.
assert.deepEqual(R.fromSent(undefined), { sample: 6000, cutoff: 3000, regions: null });
const sent = {
  sample: '8000 mm',
  cutoff: '6500 mm',
  regions: [
    { layer: 0, across: ['0 mm', '20 mm'], up: [{ base: '0 mm' }, { top: '1500 mm' }], extends: 'bottom' },
    { layer: 1, across: ['0 mm', '20 mm'], up: [{ top: '1500 mm' }, { top: '0 mm' }] },
    { layer: 1, across: ['20 mm', '220 mm'], up: [{ base: '0 mm' }, { top: '0 mm' }] },
  ],
};
const held = R.fromSent(sent);
assert.deepEqual(held, {
  sample: 8000,
  cutoff: 6500,
  regions: [
    { layer: 0, across: [0, 20], up: [{ base: 0 }, { top: 1500 }], extends: 'bottom' },
    { layer: 1, across: [0, 20], up: [{ top: 1500 }, { top: 0 }], extends: 'none' },
    { layer: 1, across: [20, 220], up: [{ base: 0 }, { top: 0 }], extends: 'none' },
  ],
});
// What OK sends is what was listed, the Sample Height and cut-off always.
assert.deepEqual(R.toSent(held), sent);
assert.deepEqual(R.toSent(R.fromSent(undefined)), { sample: '6000 mm', cutoff: '3000 mm' });

// A boundary below the cut-off is kept from the base, one at it or above from the top (a split at
// exactly the cut-off was kept from the top, read); the base and top are themselves.
assert.deepEqual([R.riseAt(2999, 6000, 3000), R.riseAt(3000, 6000, 3000), R.riseAt(5000, 6000, 3000)], [{ base: 2999 }, { top: 3000 }, { top: 1000 }]);
assert.deepEqual([R.riseAt(0, 6000, 3000), R.riseAt(6000, 6000, 3000)], [{ base: 0 }, { top: 0 }]);
assert.deepEqual([R.upAt({ base: 1000 }, 6000), R.upAt({ top: 1500 }, 8000)], [1000, 6500]);

// A new Sample Height moves the cut-off to the lowest boundary kept from the top, or the top itself
// (read: 6000 to 8000 with a boundary 1500 from the top gave 6500; the plain type gave the new
// height; 1600 with a boundary 1500 from the top gave 100). The same height again changes nothing.
const fromTop = { sample: 6000, cutoff: 3000, regions: [{ layer: 0, across: [0, 20], up: [{ top: 1500 }, { top: 0 }], extends: 'none' }, { layer: 0, across: [0, 20], up: [{ base: 0 }, { top: 1500 }], extends: 'none' }] };
assert.equal(R.withSample(fromTop, 8000).vertical.cutoff, 6500);
assert.equal(R.withSample(fromTop, 1600).vertical.cutoff, 100);
assert.deepEqual(R.withSample(R.fromSent(undefined), 4000).vertical, { sample: 4000, cutoff: 4000, regions: null });
assert.equal(R.withSample(fromTop, 6000).vertical, fromTop);
// A height no taller than the least a wall of the type may be is refused, equal included (read:
// 1500 from the top refused 1500 and took 1600; 2000 from the base refused 2000 and took 2001).
assert.equal(R.withSample(fromTop, 1500).error, 'a Sample Height of 1500 mm is not above 1500 mm, the least a wall of this type may be');
const fromBase = { sample: 6000, cutoff: 3000, regions: [{ layer: 0, across: [0, 20], up: [{ base: 2000 }, { top: 0 }], extends: 'none' }] };
assert.ok(R.withSample(fromBase, 2000).error);
assert.equal(R.withSample(fromBase, 2001).vertical.sample, 2001);
assert.ok(R.withSample(fromTop, 0).error);
assert.ok(R.withSample(fromTop, Number.NaN).error);
assert.deepEqual([R.leastOf(null), R.leastOf(fromTop.regions), R.leastOf(fromBase.regions)], [0, 1500, 2000]);

// The plain type's regions: each layer with a thickness its own from base to top with its
// extension, a membrane none.
const plain = R.plainRegions([{ from: 0, to: 20, extends: 'top' }, { from: 20, to: 20 }, { from: 20, to: 220 }]);
assert.deepEqual(plain, [
  { layer: 0, across: [0, 20], up: [{ base: 0 }, { top: 0 }], extends: 'top' },
  { layer: 2, across: [20, 220], up: [{ base: 0 }, { top: 0 }], extends: 'none' },
]);
const v = { sample: 6000, cutoff: 3000, regions: plain };

// The region under a point, and which of its edges is nearest it.
assert.deepEqual([R.regionAt(plain, 6000, 10, 100), R.regionAt(plain, 6000, 100, 5900), R.regionAt(plain, 6000, 300, 100)], [0, 1, -1]);
assert.deepEqual(R.nearestEdge(plain[0], 6000, 2, 3000), { way: 'side', edge: 'left' });
assert.deepEqual(R.nearestEdge(plain[0], 6000, 10, 5999), { way: 'end', edge: 'top' });
// In pixels: a point 5 mm from the side and 100 mm from the bottom, at 10 mm a pixel across and
// 400 mm a pixel up, is nearer the bottom.
assert.deepEqual(R.nearestEdge(plain[0], 6000, 5, 100, 10, 400), { way: 'end', edge: 'bottom' });

// Split across a region at the pointer's height, on a whole millimetre: below the cut-off kept from
// the base, at it or above from the top; the lower piece keeps the bottom's extension, the upper
// the top's.
const low = R.split(v, 0, 'side', 10, 999.6);
assert.deepEqual(low.slice(0, 2), [
  { layer: 0, across: [0, 20], up: [{ base: 0 }, { base: 1000 }], extends: 'none' },
  { layer: 0, across: [0, 20], up: [{ base: 1000 }, { top: 0 }], extends: 'top' },
]);
assert.deepEqual(low[2], plain[1]);
assert.deepEqual(R.split(v, 0, 'side', 10, 4500)[0].up, [{ base: 0 }, { top: 1500 }]);
// Split up a region at the pointer's depth.
assert.deepEqual(R.split(v, 1, 'end', 120.2, 10).slice(1), [
  { layer: 2, across: [20, 120], up: [{ base: 0 }, { top: 0 }], extends: 'none' },
  { layer: 2, across: [120, 220], up: [{ base: 0 }, { top: 0 }], extends: 'none' },
]);
// Not on its edge.
assert.equal(R.split(v, 0, 'side', 10, 0.2), null);
assert.equal(R.split(v, 1, 'end', 20.4, 10), null);

// Assign Layers gives the region the chosen layer.
const given = R.assign(low, 1, 2);
assert.deepEqual(given.map((r) => r.layer), [0, 2, 2]);
assert.deepEqual(low.map((r) => r.layer), [0, 0, 2]);

// Merge Regions joins a region with the one sharing the whole of its nearest edge, the merged
// region taking the layer of the one pressed and both extensions; none shares a part of an edge.
assert.equal(R.across(low, 6000, 0, 'top'), 1);
assert.equal(R.across(low, 6000, 0, 'right'), -1);
const back = R.merge(given, 6000, 0, 'top');
assert.deepEqual(back, [{ layer: 0, across: [0, 20], up: [{ base: 0 }, { top: 0 }], extends: 'top' }, plain[1]]);
assert.deepEqual(R.merge(given, 6000, 1, 'bottom')[0].layer, 2);
const wide = R.split(v, 1, 'end', 120, 10);
assert.deepEqual(R.merge(wide, 6000, 2, 'left'), plain);
assert.equal(R.merge(plain, 6000, 0, 'top'), null);

// The drawing: the wall's top at the picture's 0, the chosen layer's regions outlined.
const svg = R.svgOf({ sample: 6000, regions: low }, (layer) => ['#111', '#222', '#333'][layer], 0, 1);
assert.match(svg, /<rect data-region="0" data-layer="0" x="0" y="5000" width="20" height="1000" fill="#111" stroke="#2a5bd7"/);
assert.match(svg, /<rect data-region="1" data-layer="0" x="0" y="0" width="20" height="5000"/);
assert.match(svg, /<rect data-region="2" data-layer="2" x="20" y="0" width="200" height="6000" fill="#333" stroke="#000"/);
console.log('wall regions: every check passed');
