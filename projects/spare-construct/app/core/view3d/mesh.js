// The 3D view's triangles as the graphics card gets them: the one place the form they are sent in is
// chosen (piece A117, the second of the 3D view's pieces). Pure functions: nothing here touches
// three.js, the page or the store; the store hands in a display's mesh and writes what comes back.
//
// What it sends. A shape is the corners its triangles use, each once (a corner several triangles
// share is one corner), and three indices per triangle: 12 bytes a corner and 12 bytes a triangle
// (6 where the batch's corners fit 16 bits), where each triangle used to carry three corners of its
// own with a direction on each (72 bytes). The direction of a flat face is not sent: the card works
// it out from the face itself (`flatShading` on the paint), so the same corner serves every face it
// meets. Each triangle keeps the corner order it was given. Turning a model's z-up into the card's
// y-up is a reflection, which turns every triangle inside out for the card, so the triangles cannot be
// drawn one side only without turning them back (swapping two corners of each); and both sides are
// drawn (`DoubleSide` in `prepare`), because that was measured against drawing the front only and
// the front only does not give the same picture: on the check page's 800-element block it differs in
// 89 pixels in software and 79 on the card, by up to 40 of 255, at the edges of wall tops, where drawing
// both sides leaves a far wall's hidden side showing; the same pixels differ with the old view's own
// unshared triangles, so it is the side and not the shared corners. Swapping two corners also changes
// which of two faces at the same depth wins, and the airport has thousands (layers touching layers), so
// the order is kept: that moved 0.2% of the drawn pixels. A shape that is not closed (a single sheet) is
// drawn from both sides, as it always was.
//
// What it joins. Triangles of one shape are given as ranges of the display's triangles, one range per
// part, and come back as one shape: an element's parts of the same paint are one item for the card (a
// curtain wall's 90 panes and bars of two materials are two items, not 90). Corners are numbered in
// the order the triangles first use them, so a shape's first corner is the first corner of its first
// triangle.
//
// Positions. In the card's axes (model x, z, y), less the origin the store has chosen for a model far
// from zero (`offset`, model mm), worked out in double precision and then held as 32-bit numbers.
//
// Depends on: nothing. Used by: store.js. Anything that is not triangles (the paint, which batch,
// which slot) is the store's.

/**
 * The paint settings the triangles of `cardMesh` need: the face's direction is worked out by the
 * card (there is no direction on any corner), and both sides are drawn (see the header). Applied by
 * the store to every paint it draws with, so a paint made without them (a test's, the check page's)
 * still draws the right way.
 *
 * @param {object} THREE the three.js module.
 * @param {object} paint a three.js material.
 * @returns {object} the same paint.
 */
export function prepare(THREE, paint) {
  if (paint.flatShading !== true || paint.side !== THREE.DoubleSide) {
    paint.flatShading = true;
    paint.side = THREE.DoubleSide;
    paint.needsUpdate = true;
  }
  return paint;
}

/**
 * One shape for the card, from a display's mesh.
 *
 * @param {{ positions: ArrayLike<number>, indices: ArrayLike<number> }} mesh a display's mesh: corners
 *   as x, y, z in model mm and three corner numbers a triangle, model z up.
 * @param {Array<[number, number]> | null} ranges the triangles to take, as [first triangle, how many]
 *   (a part's `triangles`), joined in this order; null takes every triangle.
 * @param {[number, number, number]} offset the origin to take off the corners, model mm (x, y, z).
 * @returns {{ positions: Float32Array, indices: Uint32Array, vertices: number, triangles: number,
 *   min: [number, number, number], max: [number, number, number] }} the corners as x, y, z in the
 *   card's axes (so the box `min` and `max` is too), the triangles' corner numbers in the order the
 *   mesh gave them, and how many corners and triangles there are.
 */
export function cardMesh(mesh, ranges, offset) {
  const { positions, indices } = mesh;
  const [ox, oy, oz] = offset;
  const take = ranges ?? [[0, Math.floor(indices.length / 3)]];
  let triangles = 0;
  for (const [, count] of take) triangles += count;

  const numbered = new Int32Array(Math.floor(positions.length / 3)).fill(-1); // model corner -> this shape's corner
  const used = []; // this shape's corners, as model corner numbers, in the order the triangles first use them
  const number = (corner) => {
    let n = numbered[corner];
    if (n < 0) {
      n = used.length;
      numbered[corner] = n;
      used.push(corner);
    }
    return n;
  };
  const out = new Uint32Array(triangles * 3);
  let at = 0;
  for (const [first, count] of take) {
    for (let i = first * 3, end = (first + count) * 3; i < end; i += 3) {
      out[at] = number(indices[i]);
      out[at + 1] = number(indices[i + 1]);
      out[at + 2] = number(indices[i + 2]);
      at += 3;
    }
  }

  const points = new Float32Array(used.length * 3);
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (let n = 0; n < used.length; n += 1) {
    const corner = used[n] * 3;
    // Held as 32-bit numbers, so the box is of what the card will have, not of what was asked for.
    points[n * 3] = positions[corner] - ox;
    points[n * 3 + 1] = positions[corner + 2] - oz;
    points[n * 3 + 2] = positions[corner + 1] - oy;
    for (let k = 0; k < 3; k += 1) {
      min[k] = Math.min(min[k], points[n * 3 + k]);
      max[k] = Math.max(max[k], points[n * 3 + k]);
    }
  }
  return { positions: points, indices: out, vertices: used.length, triangles, min, max };
}
