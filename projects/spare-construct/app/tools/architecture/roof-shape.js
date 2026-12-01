// Tool: a flat roof's shape edits (piece A121): points and edges raised or lowered for falls to outlets, points added, edges split.

import { provide } from '../../core/late.js';
import { isRoof } from './roof.js';
import { slabShape } from './slab-shape.js';

// --- A flat roof's shape edits ---
// The points, split lines, supports, heights and reset are the shared slab shape tool's
// (slab-shape.js, `roof.shape.*`). A point's height is from the roof's plain top face, so an outlet
// is a point lowered; a height set on a split line raises or lowers both its ends, so an edge is
// raised or lowered; a point put on an edge splits it. Every layer follows the top, so the roof
// keeps its thickness and falls to the outlet. A roof that rises from an edge keeps its pitch: the
// part says so instead of offering edits, and the server refuses them in words if they are sent.
// The roof tool's palette asks for the part (`late.roofTopHtml`); the plan draws the points, lines
// and creases as a layer over the elements.

const roof = slabShape({ name: 'roof', isKind: isRoof, height: '-30 mm' });

/**
 * The roof's shape part: the shared one on a flat roof, a line of words on one that rises from an edge,
 * and nothing until the roof's form is known (its filling has not come), so a pitched roof never shows
 * the controls for a moment.
 */
function roofTopHtml(piece) {
  const form = piece.fill?.recipe?.args?.form;
  if (!form) return '';
  if (form !== 'flat') {
    return '<span class="lbl">Shape</span><p class="pad small muted" data-roof-top-pitched>Falls are shaped on a flat roof. A roof that rises from an edge keeps its pitch: make it flat first.</p>';
  }
  return roof.html(piece);
}

// What files loaded before this one use from it, bound once it has loaded.
provide({ get roofTopHtml() { return roofTopHtml; } });
