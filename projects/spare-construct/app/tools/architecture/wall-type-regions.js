// Tool: a wall type's regions in Edit Assembly's section preview (job 28.35, piece A260), as the
// other program's Modify Vertical Structure makes them: Split Region, Merge Regions and Assign
// Layers, and the Sample Height and cut-off height they are drawn and sorted by. construct-walls
// (crates/construct-walls/src/vertical.rs) holds the rules and checks what OK sends; this file only
// edits the picture of them that the box holds, in millimetres.
//
// A region is a rectangle of the section: `across` two depths from the exterior face, `up` two rises,
// each `{ base: mm }` up from the wall's base or `{ top: mm }` down from its top, and `extends` where
// it runs past the wall's top or base. The section is drawn at the Sample Height. A boundary drawn
// across a region below the cut-off height is kept from the base and one at it or above from the
// top; a new Sample Height moves the cut-off to the lowest boundary kept from the top, or the top
// itself with none (all read 12 Dec 2026 by the other program's programming interface: its regions,
// split, assigned and merged; its Sample Height and cut-off height).
//
// How a press picks, in the other program's window, was NOT read: its preview takes no input sent
// by window messages, and nothing here clicks the owner's screen. So, until it is read: Split Region
// splits the region under the pointer across at the pointer's height when the pointer is nearer
// one of its sides than its top or bottom, and up at the pointer's depth otherwise; Merge Regions
// joins the region under the pointer with the one across its nearest edge, the merged region taking
// the layer of the region under the pointer; Assign Layers gives the region under the pointer to the
// layer of the chosen row. A split falls on a whole millimetre.
//
// The functions down to `svgOf` touch nothing of the page: tests/browser/check_wall_regions.mjs runs
// them in Node.

/** The Sample Height of a new type, as construct-walls' SAMPLE. */
export const SAMPLE_MM = 6000;

/** A typed length ("1000 mm") as millimetres; NaN when it is not one. */
const mmOf = (text) => Number.parseFloat(String(text));

/** How far up the section drawn at `sample` a rise is. */
export const upAt = (rise, sample) => ('base' in rise ? rise.base : sample - rise.top);

/** A height up the section drawn at `sample` as a rise: the base and top themselves, and a boundary
 *  below the cut-off height kept from the base, one at it or above from the top. */
export function riseAt(v, sample, cutoff) {
  if (v <= 0) return { base: 0 };
  if (v >= sample) return { top: 0 };
  return v < cutoff ? { base: v } : { top: sample - v };
}

/** A type's vertical structure as the type listing sends it (`assembly.vertical`, only what is not
 *  its default), as the box holds it: `{ sample, cutoff, regions }`, regions null for the plain type. */
export function fromSent(vertical) {
  const sample = vertical?.sample === undefined ? SAMPLE_MM : mmOf(vertical.sample);
  const cutoff = vertical?.cutoff === undefined ? sample / 2 : mmOf(vertical.cutoff);
  const rise = (sent) => ('base' in sent ? { base: mmOf(sent.base) } : { top: mmOf(sent.top) });
  const regions = vertical?.regions?.length
    ? vertical.regions.map((region) => ({
        layer: region.layer,
        across: region.across.map(mmOf),
        up: region.up.map(rise),
        extends: region.extends ?? 'none',
      }))
    : null;
  return { sample, cutoff, regions };
}

/** What `wall.type.layers` takes as `vertical`: the Sample Height and cut-off height always, the
 *  regions when the type has them. */
export function toSent({ sample, cutoff, regions }) {
  const mm = (value) => `${value} mm`;
  const sent = { sample: mm(sample), cutoff: mm(cutoff) };
  if (regions?.length) {
    sent.regions = regions.map((region) => {
      const one = {
        layer: region.layer,
        across: region.across.map(mm),
        up: region.up.map((rise) => ('base' in rise ? { base: mm(rise.base) } : { top: mm(rise.top) })),
      };
      if (region.extends && region.extends !== 'none') one.extends = region.extends;
      return one;
    });
  }
  return sent;
}

/** The plain type's regions: each layer with a thickness its own from base to top, with its layer's
 *  `extends` (a type with regions extends its regions, not its layers). `layers`: `{from, to,
 *  extends}` from the exterior face, by layer index. */
export function plainRegions(layers) {
  const regions = [];
  layers.forEach((layer, at) => {
    if (layer.to > layer.from) regions.push({ layer: at, across: [layer.from, layer.to], up: [{ base: 0 }, { top: 0 }], extends: layer.extends ?? 'none' });
  });
  return regions;
}

/** A region's box in the section drawn at `sample`: `[x0, x1]` across and `[y0, y1]` up. */
export const boxOf = (region, sample) => ({ x: region.across, y: region.up.map((rise) => upAt(rise, sample)) });

/** How tall a wall of these regions must be, more than this: the farthest rise from the base and the
 *  farthest from the top, added. */
export function leastOf(regions) {
  let base = 0;
  let top = 0;
  for (const rise of (regions ?? []).flatMap((region) => region.up)) {
    if ('base' in rise) base = Math.max(base, rise.base);
    else top = Math.max(top, rise.top);
  }
  return base + top;
}

/** The structure drawn at a new Sample Height: the cut-off moves to the lowest boundary kept from the
 *  top, or the top itself; the same height again changes nothing. A refusal in words for a height no
 *  taller than the least a wall of the type may be, or not above 0. */
export function withSample(vertical, sample) {
  if (!(sample > 0)) return { error: `a Sample Height of ${sample} mm is not above 0` };
  if (sample === vertical.sample) return { vertical };
  const least = leastOf(vertical.regions);
  if (sample <= least) return { error: `a Sample Height of ${sample} mm is not above ${least} mm, the least a wall of this type may be` };
  const farthest = Math.max(0, ...(vertical.regions ?? []).flatMap((region) => region.up).filter((rise) => 'top' in rise).map((rise) => rise.top));
  return { vertical: { ...vertical, sample, cutoff: sample - farthest } };
}

/** The region whose box holds the point `(x, y)` (across, up), by its index; -1 for none. */
export function regionAt(regions, sample, x, y) {
  return regions.findIndex((region) => {
    const box = boxOf(region, sample);
    return box.x[0] <= x && x <= box.x[1] && box.y[0] <= y && y <= box.y[1];
  });
}

/** Which way the region `k` is nearest an edge to `(x, y)`, its distances scaled by `perX` and
 *  `perY` (millimetres a pixel): `side` (its exterior or interior face) or `end` (its bottom or
 *  top), with the nearest edge itself. */
export function nearestEdge(region, sample, x, y, perX = 1, perY = 1) {
  const box = boxOf(region, sample);
  const edges = [
    ['side', 'left', (x - box.x[0]) / perX],
    ['side', 'right', (box.x[1] - x) / perX],
    ['end', 'bottom', (y - box.y[0]) / perY],
    ['end', 'top', (box.y[1] - y) / perY],
  ];
  edges.sort((a, b) => a[2] - b[2]);
  return { way: edges[0][0], edge: edges[0][1] };
}

/** The regions with region `k` split at `(x, y)`: across at height `y` (`way` 'side') or up at depth
 *  `x` (`way` 'end'), each on a whole millimetre; null where the split would fall on its edge. */
export function split(vertical, k, way, x, y) {
  const { sample, cutoff } = vertical;
  const regions = vertical.regions;
  const region = regions[k];
  const box = boxOf(region, sample);
  const pieces = [];
  if (way === 'side') {
    const v = Math.round(y);
    if (!(box.y[0] < v && v < box.y[1])) return null;
    const at = riseAt(v, sample, cutoff);
    // The lower piece keeps the bottom's extension, the upper the top's.
    pieces.push({ ...region, up: [region.up[0], at], extends: region.extends === 'both' || region.extends === 'bottom' ? 'bottom' : 'none' });
    pieces.push({ ...region, up: [at, region.up[1]], extends: region.extends === 'both' || region.extends === 'top' ? 'top' : 'none' });
  } else {
    const d = Math.round(x);
    if (!(box.x[0] < d && d < box.x[1])) return null;
    pieces.push({ ...region, across: [region.across[0], d] });
    pieces.push({ ...region, across: [d, region.across[1]] });
  }
  return [...regions.slice(0, k), ...pieces, ...regions.slice(k + 1)];
}

/** The region across region `k`'s edge `edge` that shares the whole of it, by its index; -1 for none. */
export function across(regions, sample, k, edge) {
  const a = boxOf(regions[k], sample);
  return regions.findIndex((other, j) => {
    if (j === k) return false;
    const b = boxOf(other, sample);
    const sameX = a.x[0] === b.x[0] && a.x[1] === b.x[1];
    const sameY = a.y[0] === b.y[0] && a.y[1] === b.y[1];
    if (edge === 'left') return sameY && b.x[1] === a.x[0];
    if (edge === 'right') return sameY && b.x[0] === a.x[1];
    if (edge === 'bottom') return sameX && b.y[1] === a.y[0];
    return sameX && b.y[0] === a.y[1];
  });
}

/** The regions with region `k` merged with the one across its edge `edge`, the merged region taking
 *  region `k`'s layer; null where no region shares the whole edge. */
export function merge(regions, sample, k, edge) {
  const j = across(regions, sample, k, edge);
  if (j < 0) return null;
  const [a, b] = [regions[k], regions[j]];
  const lower = boxOf(a, sample).y[0] <= boxOf(b, sample).y[0] ? a : b;
  const upper = lower === a ? b : a;
  const ends = new Set([lower.extends, upper.extends].flatMap((e) => (e === 'both' ? ['top', 'bottom'] : [e])));
  const extendsOf = ends.has('top') && ends.has('bottom') ? 'both' : ends.has('top') ? 'top' : ends.has('bottom') ? 'bottom' : 'none';
  const merged = edge === 'left' || edge === 'right'
    ? { ...a, across: [Math.min(a.across[0], b.across[0]), Math.max(a.across[1], b.across[1])], extends: extendsOf }
    : { ...a, up: [lower.up[0], upper.up[1]], extends: extendsOf };
  return regions.flatMap((region, at) => (at === k ? [merged] : at === j ? [] : [region]));
}

/** The regions with region `k` given to layer `layer`. */
export const assign = (regions, k, layer) => regions.map((region, at) => (at === k ? { ...region, layer } : region));

/** The section's drawing of the regions: each region a rectangle of its layer's cut colour (`colourOf`
 *  by layer index), the regions of layer `chosen` outlined; drawn at the Sample Height with the
 *  wall's top at 0 (the picture's y runs down). `per` is millimetres a pixel. */
export function svgOf(vertical, colourOf, chosen, per) {
  const { sample, regions } = vertical;
  return regions
    .map((region, k) => {
      const box = boxOf(region, sample);
      const on = region.layer === chosen;
      return `<rect data-region="${k}" data-layer="${region.layer}" x="${box.x[0]}" y="${sample - box.y[1]}" width="${box.x[1] - box.x[0]}" height="${box.y[1] - box.y[0]}" fill="${colourOf(region.layer)}" stroke="${on ? '#2a5bd7' : '#000'}" stroke-width="${(on ? 2 : 0.5) * per}"${on ? ' class="wall-ea-chosen"' : ''}/>`;
    })
    .join('');
}
