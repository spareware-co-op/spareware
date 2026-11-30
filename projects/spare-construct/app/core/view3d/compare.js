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
// directions: 8 pixels of 36,000 in software, 3 on the card, all by 1). Every pixel must be equal.
//
// The order. Where faces lie at the same depth (the layers of a wall touch), the one drawn first wins the
// pixel, and the library draws a batch's items in the order of their distance from the camera, worked
// out for every item on every frame. One item for an element and paint changes that order, so a view
// that sorts per part cannot be matched where faces tie (the airport: 73 pixels differ between the view
// before this piece drawn with its sort on and with it off). So the comparison draws both with the
// sort off, in the order the items were put in; a view with the sort on is drawn too, for the figure
// (`sorted`), and not judged.
//
// Depends on: three.js (handed in) and the view's `elementMeshes`. Draws on a canvas of its own.

/**
 * The view as the scene store first drew it (piece A116), without the direction held on each corner:
 * one batched mesh per paint, an item for every part of every element, corners unshared, the placement
 * in the item's matrix, both sides drawn. The paints handed in are set to work out each face's direction
 * on the card, as the store sets its own.
 *
 * @param {object} THREE the three.js module.
 * @param {Record<string, object>} paints a material per element kind, with `other` for the rest.
 * @param {(material: string) => object | null} [partPaint] the paint of a part made of `material`.
 */
export function referenceView(THREE, paints, partPaint = () => null) {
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
      const byPaint = new Map(); // paint -> [{ geometry, corners, at }]
      for (const piece of pieces) {
        if (!piece.shape) continue;
        const { mesh, parts } = piece.shape.displays[0];
        const kind = paints[piece.el.kind] || paints.other;
        const { x, y, z } = piece.el.placement;
        const ranges = parts?.length ? parts.map((part) => [part.triangles, partPaint(part.material) || kind]) : [[[0, mesh.indices.length / 3], kind]];
        for (const [[first, count], paint] of ranges) {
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
          byPaint.get(paint).push({ geometry, corners: count * 3, at: [x, z, y] });
          items += 1;
          total += count * 3;
        }
      }
      // The batches are drawn by their material, and each in the order its items were put in.
      for (const [paint, items] of [...byPaint].sort((a, b) => a[0].id - b[0].id)) {
        paint.flatShading = true;
        paint.needsUpdate = true;
        const batch = new THREE.BatchedMesh(items.length, items.reduce((n, item) => n + item.corners, 0), 0, paint);
        for (const item of items) {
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
 * own and gives back the pixels. The scene is the page's: its lights, its lens, a plain background.
 *
 * @param {object} THREE the three.js module.
 * @param {Function} make `(THREE, paints, partPaint) => { group, update }`.
 * @param {Array<Array<object>>} steps the pieces handed to `update` one after another; the last is drawn.
 * @param {{ camera: number[], look: number[] }} target where the camera is and what it looks at.
 * @param {{ width?: number, height?: number, sorted?: boolean }} [options] `sorted` leaves the library's
 *   per-frame sort on (the page's own way); the check turns it off, see the header.
 * @returns {Uint8Array} the pixels, rows from the bottom, four bytes each.
 */
export function pixelsOf(THREE, make, steps, target, { width = 320, height = 240, sorted = false } = {}) {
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
  const paint = (c) => new THREE.MeshLambertMaterial({ color: new THREE.Color(c), side: THREE.DoubleSide });
  const paints = { wall: paint('#6b6b66'), door: paint('#2f6fb3'), other: paint('#c9c6bd') };
  const layers = { gypsum: paint('#e8e4d8'), frame: paint('#a8855a'), cladding: paint('#4f6b5c') };
  const view = make(THREE, paints, (material) => layers[material] || null);
  scene.add(view.group);
  for (const pieces of steps) view.update(pieces);
  if (!sorted) for (const batch of view.group.children) if (batch.isBatchedMesh) batch.sortObjects = false;
  renderer.render(scene, camera);
  const gl = renderer.getContext();
  const out = new Uint8Array(width * height * 4);
  gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, out);
  renderer.dispose();
  renderer.forceContextLoss();
  return out;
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
 * The reference view and the store's view drawn from the same camera, and what differs.
 *
 * @param {object} THREE the three.js module.
 * @param {Function} elementMeshes the view under test (view3d.js).
 * @param {Array<Array<object>>} steps the pieces handed to `update` one after another; the last is drawn.
 * @param {{ camera: number[], look: number[] }} target where the camera is and what it looks at.
 * @param {{ width?: number, height?: number }} [options] the picture's size (default 320 by 240).
 * @returns {{ drawn: number, differing: number, largest: number, where: Array<Array<number|string>> }} `drawn`
 *   is how many pixels of the reference are not the background, so that two empty pictures do not count as equal.
 */
export function compare(THREE, elementMeshes, steps, target, options = {}) {
  const { width = 320 } = options;
  const wanted = pixelsOf(THREE, referenceView, [steps[steps.length - 1]], target, options);
  const got = pixelsOf(THREE, elementMeshes, steps, target, options);
  let drawn = 0;
  for (let i = 0; i < wanted.length; i += 4) {
    if (wanted[i] !== 244 || wanted[i + 1] !== 244 || wanted[i + 2] !== 242) drawn += 1; // the background of pixelsOf
  }
  return { drawn, ...differences(wanted, got, width) };
}
