// Step: what the camera cannot see is left out of the draw, by cell block (piece A128, plan job 15.5).
//
// Before each frame of the 3D view, the store's cell blocks (core/view3d/blocks.js: 40 m blocks of
// the server's 5 m cells) that lie wholly outside what the camera sees are left out, and every other
// block is drawn: the library then never looks at the items of a block left out. The picture is the
// same as with every block drawn (blocks.js says why).
//
// Depends on: the registry's `steps3d` kind (core/registry.js) and the store's `cull`. It registers
// itself when it loads (core/view3d/index.js lists it); deleting this file and its line there draws
// every block again, as the view did before.

import { register } from '../../registry.js';

register.steps3d({
  id: 'cells',
  order: 10,
  step: ({ camera, store }) => store.cull(camera),
});
