// A picture check of the 3D view, for tests (piece A117): the elements drawn by the view as the scene
// store first drew them (one batched mesh per paint, one item for every part, each with corners of
// its own, nothing shared, nothing joined) and by the view now, and the pixels compared. It is loaded
// only by view3d-check.html and by the two-browser test's 3D section; the page itself never imports it.
//
// What it judges. The reference is built to differ from the view in only what the piece changes: the
// corners shared and indexed, the parts of a paint joined. It draws in the same way otherwise: the
// same batches, the same placement by an item's matrix in the shader (placing at build time rounds
// differently, and at faces that lie at the same depth, rounding decides the pixel), the same order of
// triangles, and the direction of a flat face worked out by the card (a stored direction comes from
// other arithmetic and moves a few pixels by 1 of 255; the airport, against the view with stored
// directions: 8 pixels of 36,000 in software, 3 on the card, all by 1). The paints are handed to both
// views as the page makes them (single sided); each view sets what it draws with, so a view that forgot
// to draw both sides would show. No tolerance: with the library's sort off, every pixel must be equal.
//
// The order. Where faces lie at the same depth (the layers of a wall touch), the one drawn first wins the
// pixel. A batch's items are drawn in their instance order when the library's per-frame sort is off, and
// the batches are drawn by their paint's id: the library sorts opaque objects by material id, so the
// order a view makes its batches in does not matter (making the reference's in the order its paints
// were first used gives the same pixels on the check page's case that uses them against the order of
// their ids; that case would fail if a view ever set a draw order of its own). The reference follows
// the instance order: each of its batches holds its items in the order the store holds the same parts
// (`storeOrder`), so the check does not depend on how the store gives freed slots out again. With the sort on, as the page draws, the library orders
// items by their distance from the camera, and one item for an element and paint has one distance where
// the reference has one for every part, so pixels at ties may differ (the airport: 73 pixels differ
// between the view before this piece drawn with its sort on and with it off). That is judged without
// a tolerance too: the pixels where the reference's own picture depends on the order (its sort on
// against its sort off) are the ties; the view with its sort on may differ from the reference with its
// sort on only there, and any difference elsewhere is an error (`sorted.outside`).
//
// Depends on: three.js (handed in). The view under test is handed in too (view3d.js's `elementMeshes`);
// its `store` is read only for the order. Draws on a canvas of its own.

/**
 * Where the store holds each part: the instance of the slot that has it, so the reference can draw its
 * items in the order the store's batches hold theirs.
 *
 * @param {{ slots: (id: string) => Array<{ instance: number, parts: number[] }> }} store the view's store.
 * @returns {(id: string, part: number) => number} the instance, or Infinity for a part the store lacks.
 */
export function storeOrder(store) {
  const known = new Map();
  return (id, part) => {
    if (!known.has(id)) known.set(id, store.slots(id));
    return known.get(id).find((slot) => slot.parts.includes(part))?.instance ?? Infinity;
  };
}

/**
 * The view as the scene store first drew it (piece A116), without the direction held on each corner:
 * one batched mesh per paint, an item for every part of every element, corners unshared, the placement
 * in the item's matrix, both sides drawn. The paints handed in are set to work out each face's direction
 * on the card and to draw both sides, as the store sets its own.
 *
 * @param {object} THREE the three.js module.
 * @param {Record<string, object>} paints a material per element kind, with `other` for the rest.
 * @param {(material: string) => object | null} [partPaint] the paint of a part made of `material`.
 * @param {(id: string, part: number) => number} [order] the place of a part among the items of its paint
 *   (`storeOrder`); without it, the order the pieces and their parts come in.
 */
export function referenceView(THREE, paints, partPaint = () => null, order = null) {
  const group = new THREE.Group();
  const spot = new THREE.Matrix4();
  let items = 0;
  let total = 0; // corners held
  return {
    group,
    // What it holds, as view3d-check.html prints it: an item for every part, and a position and a direction (24 bytes) on each corner, as the store held them.
    held: () => ({ items, corners: total, indices: 0, bytes: total * 24 }),
    update(pieces) {
      for (const batch of group.children) batch.dispose();
      group.clear();
      items = 0;
      total = 0;
      const byPaint = new Map(); // paint -> [{ geometry, corners, at, place }]
      for (const piece of pieces) {
        if (!piece.shape) continue;
        const { mesh, parts } = piece.shape.displays[0];
        const kind = paints[piece.el.kind] || paints.other;
        const { x, y, z } = piece.el.placement;
        const ranges = parts?.length ? parts.map((part) => [part.triangles, partPaint(part.material) || kind]) : [[[0, mesh.indices.length / 3], kind]];
        ranges.forEach(([[first, count], paint], n) => {
          const corners = new Float32Array(count * 9);
          for (let t = 0; t < count * 3; t += 1) {
            const corner = mesh.indices[first * 3 + t] * 3;
            corners[t * 3] = mesh.positions[corner];
            corners[t * 3 + 1] = mesh.positions[corner + 2];
            corners[t * 3 + 2] = mesh.positions[corner + 1];
          }
          const geometry = new THREE.BufferGeometry();
          geometry.setAttribute('position', new THREE.BufferAttribute(corners, 3));
          if (!byPaint.has(paint)) byPaint.set(paint, []);
          byPaint.get(paint).push({ geometry, corners: count * 3, at: [x, z, y], place: order ? [order(piece.el.id, n), n] : [0, 0] });
          items += 1;
          total += count * 3;
        });
      }
      // The batches in the order of their paints' ids, and each holds its items in the order of their places
      // (Array.sort is stable, so items of one place stay in the order they came: a slot's parts in order).
      for (const [paint, held] of [...byPaint].sort((a, b) => a[0].id - b[0].id)) {
        paint.flatShading = true;
        paint.side = THREE.DoubleSide;
        paint.needsUpdate = true;
        held.sort((a, b) => a.place[0] - b.place[0] || a.place[1] - b.place[1]);
        const batch = new THREE.BatchedMesh(held.length, held.reduce((n, item) => n + item.corners, 0), 0, paint);
        for (const item of held) {
          const instance = batch.addInstance(batch.addGeometry(item.geometry));
          batch.setMatrixAt(instance, spot.makeTranslation(...item.at));
          item.geometry.dispose();
        }
        group.add(batch);
      }
    },
  };
}

/**
 * Draws `pieces` with `make` (a view maker: `referenceView` or `elementMeshes`) on a canvas of its
 * own and gives back the pixels and the view. The scene is the page's: its lights, its lens, a plain
 * background, paints as the page makes them.
 *
 * @param {object} THREE the three.js module.
 * @param {Function} make `(THREE, paints, partPaint, order) => { group, update }`.
 * @param {Array<Array<object>>} steps the pieces handed to `update` one after another; the last is drawn.
 * @param {{ camera: number[], look: number[] }} target where the camera is and what it looks at.
 * @param {{ width?: number, height?: number, sorted?: boolean, order?: Function }} [options] `sorted`
 *   leaves the library's per-frame sort on (the page's own way); `order` is handed to `make`.
 * @returns {{ pixels: Uint8Array, view: object }} the pixels, rows from the bottom, four bytes each.
 */
export function draw(THREE, make, steps, target, { width = 320, height = 240, sorted = false, order = null } = {}) {
  const scene = new THREE.Scene();
  scene.background = new THREE.Color('#f4f4f2');
  scene.add(new THREE.AmbientLight(0xffffff, 1.6));
  const sun = new THREE.DirectionalLight(0xffffff, 1.6);
  sun.position.set(1, 3, 2);
  scene.add(sun);
  const camera = new THREE.PerspectiveCamera(45, width / height, 100, 500000);
  camera.position.set(...target.camera);
  camera.lookAt(...target.look);
  const renderer = new THREE.WebGLRenderer({ antialias: false, preserveDrawingBuffer: true });
  renderer.setPixelRatio(1);
  renderer.setSize(width, height, false);
  const paint = (c) => new THREE.MeshLambertMaterial({ color: new THREE.Color(c) });
  const paints = { wall: paint('#6b6b66'), door: paint('#2f6fb3'), other: paint('#c9c6bd') };
  const layers = { gypsum: paint('#e8e4d8'), frame: paint('#a8855a'), cladding: paint('#4f6b5c') };
  const view = make(THREE, paints, (material) => layers[material] || null, order);
  scene.add(view.group);
  for (const pieces of steps) view.update(pieces);
  for (const batch of view.group.children) if (batch.isBatchedMesh) batch.sortObjects = sorted;
  renderer.render(scene, camera);
  const gl = renderer.getContext();
  const pixels = new Uint8Array(width * height * 4);
  gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  renderer.dispose();
  renderer.forceContextLoss();
  return { pixels, view };
}

/**
 * How many pixels differ between two pictures of one size, how much the largest does (of 255), and
 * where the first few are.
 *
 * @param {Uint8Array} a pixels.
 * @param {Uint8Array} b pixels.
 * @param {number} width the pictures' width.
 * @returns {{ differing: number, largest: number, where: Array<Array<number|string>> }}
 */
export function differences(a, b, width) {
  let differing = 0;
  let largest = 0;
  const where = [];
  for (let i = 0; i < a.length; i += 4) {
    const d = Math.max(Math.abs(a[i] - b[i]), Math.abs(a[i + 1] - b[i + 1]), Math.abs(a[i + 2] - b[i + 2]));
    if (d === 0) continue;
    differing += 1;
    largest = Math.max(largest, d);
    if (where.length < 12) where.push([(i / 4) % width, Math.floor(i / 4 / width), [...a.slice(i, i + 3)].join(), [...b.slice(i, i + 3)].join()]);
  }
  return { differing, largest, where };
}

/**
 * The judgement of the pictures drawn with the library's sort on: the ties are the pixels where the
 * reference's own picture depends on the order (its sort on against its sort off); the view's picture
 * may differ from the reference's only there. No tolerance.
 *
 * @param {Uint8Array} referenceOff the reference, sort off.
 * @param {Uint8Array} referenceOn the reference, sort on.
 * @param {Uint8Array} viewOn the view, sort on.
 * @param {number} width the pictures' width.
 * @returns {{ ties: number, differing: number, outside: number, where: Array<Array<number|string>> }}
 *   how many pixels are ties, how many pixels differ, how many of those are not ties (an error if any),
 *   and where the first few of those are.
 */
export function outsideTies(referenceOff, referenceOn, viewOn, width) {
  let ties = 0;
  let differing = 0;
  let outside = 0;
  const where = [];
  for (let i = 0; i < referenceOn.length; i += 4) {
    const same = (a, b) => a[i] === b[i] && a[i + 1] === b[i + 1] && a[i + 2] === b[i + 2];
    const tie = !same(referenceOff, referenceOn);
    if (tie) ties += 1;
    if (same(referenceOn, viewOn)) continue;
    differing += 1;
    if (!tie) {
      outside += 1;
      if (where.length < 12) where.push([(i / 4) % width, Math.floor(i / 4 / width), [...referenceOn.slice(i, i + 3)].join(), [...viewOn.slice(i, i + 3)].join()]);
    }
  }
  return { ties, differing, outside, where };
}

/**
 * The reference view and the view drawn from the same camera: with the sort off every pixel must be equal;
 * with the sort on, any difference must lie at a tie (see the header).
 *
 * @param {object} THREE the three.js module.
 * @param {Function} elementMeshes the view under test (view3d.js).
 * @param {Array<Array<object>>} steps the pieces handed to `update` one after another; the last is drawn.
 * @param {{ camera: number[], look: number[] }} target where the camera is and what it looks at.
 * @param {{ width?: number, height?: number }} [options] the picture's size (default 320 by 240).
 * @returns {{ drawn: number, differing: number, largest: number, where: Array<Array<number|string>>,
 *   sorted: { ties: number, differing: number, outside: number, where: Array<Array<number|string>> } }}
 *   `drawn` is how many pixels of the reference are not the background, so that two empty pictures do
 *   not count as equal; `differing` is with the sort off; `sorted` is the judgement with it on.
 */
export function compare(THREE, elementMeshes, steps, target, options = {}) {
  const { width = 320 } = options;
  const last = steps[steps.length - 1];
  const got = draw(THREE, elementMeshes, steps, target, options);
  const order = storeOrder(got.view.store);
  const wanted = draw(THREE, referenceView, [last], target, { ...options, order });
  let drawn = 0;
  for (let i = 0; i < wanted.pixels.length; i += 4) {
    if (wanted.pixels[i] !== 244 || wanted.pixels[i + 1] !== 244 || wanted.pixels[i + 2] !== 242) drawn += 1; // the background of `draw`
  }
  const referenceOn = draw(THREE, referenceView, [last], target, { ...options, sorted: true }).pixels;
  const viewOn = draw(THREE, elementMeshes, steps, target, { ...options, sorted: true }).pixels;
  return {
    drawn,
    ...differences(wanted.pixels, got.pixels, width),
    sorted: outsideTies(wanted.pixels, referenceOn, viewOn, width),
  };
}
