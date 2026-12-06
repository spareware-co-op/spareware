// Placements: where an element's shape sits, as the server stores it and as the page draws it.
//
// The server holds a placement exactly, in the geometry kernel's grid steps (1/6,400 mm), and
// stores it as `{x, y, z}` in whole millimetres when it is on them (every record before grid
// steps, and most since) or as `{q0: [x, y, z]}` in grid steps otherwise (construct-model's
// FORMAT.md). The page draws in millimetres, so a record's placement is read into `{x, y, z}`
// millimetres as it comes in (`readElement`), a fraction where it is off the millimetre grid, and
// written back in the stored spelling as it goes out (`storedPlacement`), exactly: never rounded
// to a millimetre.

/** Grid steps in a millimetre. */
export const STEPS_PER_MM = 6400;

/** A stored placement, either spelling, in millimetres: `{x, y, z}`. */
export function placementMm(placement) {
  if (!placement || !Array.isArray(placement.q0)) return placement;
  const [x, y, z] = placement.q0.map(Number);
  return { x: x / STEPS_PER_MM, y: y / STEPS_PER_MM, z: z / STEPS_PER_MM };
}

/** Millimetres, `{x, y, z}`, in the stored spelling: whole millimetres as they are, otherwise the nearest grid steps (the steps they were read from). */
export function storedPlacement(placement) {
  if (!placement || Array.isArray(placement.q0)) return placement;
  const { x = 0, y = 0, z = 0 } = placement;
  if ([x, y, z].every(Number.isInteger)) return { x, y, z };
  return { q0: [x, y, z].map((mm) => Math.round(mm * STEPS_PER_MM)) };
}

/** A length in millimetres as typed text the server reads exactly: `1200.005 mm` (a step is 15,625 hundred-millionths of a millimetre, so 8 places hold it). */
export function typedMm(mm) {
  const steps = Math.round(mm * STEPS_PER_MM);
  const [whole, rest] = [Math.floor(Math.abs(steps) / STEPS_PER_MM), Math.abs(steps) % STEPS_PER_MM];
  const fraction = rest ? `.${String(rest * 15625).padStart(8, '0').replace(/0+$/, '')}` : '';
  return `${steps < 0 ? '-' : ''}${whole}${fraction} mm`;
}

/** An element record as the page keeps it: its placement in millimetres. */
export function readElement(el) {
  return el && Array.isArray(el.placement?.q0) ? { ...el, placement: placementMm(el.placement) } : el;
}
