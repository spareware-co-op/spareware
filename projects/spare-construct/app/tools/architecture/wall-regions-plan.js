// Tool: a wall whose type's layers change up its height in the plan (job 28.35, piece A260), as the
// other program draws it (construct-standard 02-walls, "Vertical structure"): the regions the open
// plan's cut plane crosses, each in its owner's material's cut colour. The server lists each
// region's strip with its own bottom and top above the wall's base where they are not the wall's
// (`up` on the display's plan pieces, built alike by the kernel's builder and the stand-in's); the
// page picks the ones the cut plane crosses. A cut plane below the wall's base draws its regions at
// its base, one at or above its top its regions at its top, as its outline is drawn there.

import { register } from '../../core/registry.js';
import { elevationMm } from '../../core/view3d/heights.js';
import { cutMm } from './wall-slant-plan.js';

/**
 * The plan pieces `plan` (a wall's, some with `up`) a plane `at` mm above the wall's base crosses:
 * each that stands the wall's whole height, and each whose bottom is at or below the plane and whose
 * top is above it, the plane held within the wall's bands.
 */
function crossed(plan, at) {
  const top = Math.max(...plan.filter((part) => part.up).map((part) => part.up[1]));
  const within = Math.min(Math.max(at, 0), top - 1);
  return plan.filter((part) => !part.up || (part.up[0] <= within && within < part.up[1]));
}

/** A wall with regions where the open plan cuts it (register.planCuts); undefined for any other shape. */
function regionsCut(piece) {
  const display = piece.shape?.displays?.[0];
  if (!display?.plan?.some((part) => part.up)) return undefined;
  const cut = cutMm();
  const base = elevationMm(piece.el);
  if (cut === null || base === null) return undefined;
  return { parts: crossed(display.plan, cut - base), outline: display.outline, beyond: '' };
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.planCuts({ id: 'wall-regions', cut: (piece) => regionsCut(piece) });
