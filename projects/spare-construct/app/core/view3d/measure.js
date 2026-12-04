// What the 3D view holds and what its last change wrote, as plain numbers, for tests and for the
// check page (piece A116). Nothing here changes anything: it reads the store's `inspect()` and, if
// it is given the renderer, what the renderer says it drew in its last frame.
//
// The page reaches it as `window.spare.three.stats()`; view3d-check.html and the bench call it the
// same way, so a figure means the same in all three.
//
// Depends on: store.js's `inspect()` shape, and three.js's own counters when a renderer is given.
// The textures' sizes are read from the batched mesh's own fields (`_matricesTexture`, the list of
// what to draw), which the library does not give a public way to ask for; a missing field counts as
// zero, so a library that renames one makes the figure zero, never a failure.

const bytesOf = (texture) => texture?.image?.data?.byteLength ?? 0;

/**
 * @param {{ inspect: () => object }} store the 3D view's store.
 * @param {{ info: { render: { calls: number, triangles: number } } }} [renderer] the renderer that
 *   draws it, for the calls and triangles of its last frame.
 * @returns {object} elements held, batches, shapes stored once, slots (instances: one per element and
 *   paint), corners and indices used and those with room, bytes held (corners, indices, and the
 *   tables), the origin, what the last change wrote (`last`), the cell blocks (`cells`: their side in
 *   mm, how many there are, how many of them and of the slots are left out of the draw now, and how
 *   often they were culled; piece A128), and `drawn` when a renderer is given.
 */
export function measure(store, renderer) {
  const held = store.inspect();
  const total = {
    elements: held.elements,
    batches: held.batches.length,
    cells: held.cells,
    shapes: 0,
    instances: 0,
    instance_room: 0,
    vertices: 0,
    vertex_room: 0,
    indices: 0,
    index_room: 0,
    vertex_bytes: 0,
    index_bytes: 0,
    table_bytes: 0,
    origin: held.origin,
    last: held.last,
  };
  for (const batch of held.batches) {
    total.shapes += batch.shapes;
    total.instances += batch.instances;
    total.instance_room += batch.instanceRoom;
    total.vertices += batch.vertices;
    total.vertex_room += batch.vertexRoom;
    total.indices += batch.indices;
    total.index_room += batch.indexRoom;
    const { mesh } = batch;
    for (const attribute of Object.values(mesh.geometry.attributes)) total.vertex_bytes += attribute.array.byteLength;
    total.index_bytes += mesh.geometry.index?.array.byteLength ?? 0;
    total.table_bytes += bytesOf(mesh._matricesTexture) + bytesOf(mesh._indirectTexture) + bytesOf(mesh._colorsTexture);
  }
  if (renderer) total.drawn = { calls: renderer.info.render.calls, triangles: renderer.info.render.triangles };
  return total;
}
