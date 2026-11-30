// The 3D view's own list of its own files: one line each, in the order the view asks them, as
// tools/index.js is for the tools. A file here registers itself with the page's registry when it
// loads (core/registry.js), so taking one out is deleting its file and its line. The store
// (store.js), the triangles it sends (mesh.js) and the counts (measure.js) register nothing: the
// viewport, view3d.js and the store import them, so they are not listed here.
// Loaded by core/viewport3d.js the first time the 3D view opens, never before.
// Depends on: the files it lists, and through them the registry (core/registry.js, `feeders3d`).

import './feeders/level.js';
