// Tool: a ceiling's shape edits (piece A121): points, split lines and supports, for a sloped or warped ceiling.

import { provide } from '../../core/late.js';
import { isCeiling } from './ceiling.js';
import { slabShape } from './slab-shape.js';

// --- A ceiling's shape edits ---
// The points, split lines, supports, heights and reset are the shared slab shape tool's
// (slab-shape.js, `ceiling.shape.*`). A point's height is how far the ceiling is raised (above
// zero) or lowered there from its height: every layer follows the top, so the exposed face a person
// sees from the room moves with it; the server's read-only rows give its highest and lowest points.
// The ceiling tool's palette asks for the part (`late.ceilingTopHtml`); the plan draws the points,
// lines and creases as a layer over the elements. A ceiling type has no variable layer.

const ceiling = slabShape({ name: 'ceiling', isKind: isCeiling, height: '100 mm' });

// What files loaded before this one use from it, bound once it has loaded.
provide({ get ceilingTopHtml() { return ceiling.html; } });
