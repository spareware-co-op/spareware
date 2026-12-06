// Choosing in the 3D view (piece A155, plan job 25.11; construct-standard 01-the-page.md section 4,
// which works the same in every view kind, 3D included).
//
// The 3D view chooses into the plan's selection (core/selection.js), so what is chosen here is chosen
// in the plan too, the properties palette beside the view shows it, and Delete deletes it:
//
// - The pointer over an element lights it, and once the pointer rests on it the status bar and a
//   tooltip over the view name it, as in the plan.
// - A click chooses the element under the pointer, the nearest; Ctrl (or Cmd) and a click adds it,
//   Shift and a click takes it away; a click on nothing lets go of everything (Esc too, as in the plan).
// - A press and a drag draws a box: left to right a window, which chooses each element wholly inside
//   it; right to left a crossing, which chooses each element any of its triangles touches, as drawn.
//   Neither stops at what is in front: an element behind another is inside the box too. With Ctrl
//   the box adds, with Shift it takes away.
// - Tab offers each element under the pointer in turn, the nearest first, and after each the chain
//   it is joined in, each named as it is offered; Shift and Tab goes back. A click then chooses what
//   is offered.
// - Each element chosen is drawn in the selection's colour and the one lit, if it is not chosen, in
//   the highlight's: a step before each frame hands them to the store (`tint`).
//
// The left button chooses, so the view turns with Shift and the middle button, or with the right
// button; the middle button alone pans and the wheel zooms (core/viewport3d.js sets the buttons). On a
// touch screen a tap chooses and a drag turns the view: a finger draws no box.
//
// Depends on: the store's choosing (store.js: `idAt`, `elementOf`, `ids`, `slots`, `triangles`,
// `tint`), core/selection.js (the selection, what Tab offers, the words), the registry's `steps3d`
// kind, and the page's `S` (the tool in use). core/viewport3d.js calls `watchPicks` once, when the
// view first opens, and the step registers then.

import { register } from '../registry.js';
import { DRAG_PX, REST_MS, changeBy, kindNamed, nameInStatus, offersOf, selected, wordsOf } from '../selection.js';

/** Whether two lists hold the same IDs. */
const same = (a, b) => a.length === b.length && a.every((id) => b.includes(id));

/** A rectangle of the screen from two points (`x`, `y`, or a pointer event's `clientX`, `clientY`). */
const rectOf = (a, b) => ({ left: Math.min(a.x, b.x), right: Math.max(a.x, b.x), top: Math.min(a.y, b.y), bottom: Math.max(a.y, b.y) });
const meets = (box, r) => r.left <= box.right && r.right >= box.left && r.top <= box.bottom && r.bottom >= box.top;
const within = (box, r) => r.left >= box.left && r.right <= box.right && r.top >= box.top && r.bottom <= box.bottom;

/**
 * Whether a convex polygon of the screen (its corners as [x, y], in turn) meets the rectangle `box`:
 * no line apart from the box's own sides and the polygon's edges separates them.
 */
function polygonMeets(points, box) {
  const xs = points.map(([x]) => x);
  const ys = points.map(([, y]) => y);
  if (Math.max(...xs) < box.left || Math.min(...xs) > box.right || Math.max(...ys) < box.top || Math.min(...ys) > box.bottom) return false;
  const corners = [[box.left, box.top], [box.right, box.top], [box.right, box.bottom], [box.left, box.bottom]];
  for (let i = 0; i < points.length; i += 1) {
    const [ax, ay] = points[i];
    const [bx, by] = points[(i + 1) % points.length];
    const [nx, ny] = [ay - by, bx - ax];
    if (nx === 0 && ny === 0) continue;
    const along = (list) => list.map(([x, y]) => x * nx + y * ny);
    const [mine, its] = [along(points), along(corners)];
    if (Math.max(...mine) < Math.min(...its) || Math.min(...mine) > Math.max(...its)) return false;
  }
  return true;
}

/**
 * Watches the pointer and the keys over the 3D view and chooses with them: `canvas` is the view's
 * canvas, `box` the element round it (the box being dragged and the tooltip go there), `store` the
 * view's store, and `draw()` asks the view for a frame.
 */
export function watchPicks({ THREE, camera, canvas, box, store, draw }) {
  const raycaster = new THREE.Raycaster();
  const ndc = new THREE.Vector2();
  const tokens = getComputedStyle(document.documentElement);
  const colour = (name) => new THREE.Color(tokens.getPropertyValue(name).trim());
  const CHOSEN = colour('--app-strong');
  const LIT = colour('--app');
  /** What is lit under the pointer: its IDs. */
  let lit = [];
  /** Where the pointer is over the view, in screen pixels, or null. */
  let pointer = null;
  /** What Tab offers under the pointer: where, the offers in turn (`{ kinds, primary }`), and the one shown. */
  let tabbing = null;
  /** A press on the view: where, what it does (`mode`), what Tab offered there, whether a box may be drawn and has been. */
  let press = null;
  /** The wait for the pointer to rest before what is lit is named. */
  let resting = 0;
  /** A look under the pointer waits for the next frame. */
  let looking = false;

  const choosing = () => S.tool === 'select';
  const kindOf = (id) => store.elementOf(id)?.kind ?? kindNamed(id);

  /** Each element under a point of the screen, the nearest first: `{ id, kind }`. */
  function along(x, y) {
    const rect = canvas.getBoundingClientRect();
    if (!rect.width || !rect.height) return [];
    camera.updateMatrixWorld();
    store.group.updateMatrixWorld(true);
    ndc.set(((x - rect.left) / rect.width) * 2 - 1, 1 - ((y - rect.top) / rect.height) * 2);
    raycaster.setFromCamera(ndc, camera);
    const found = [];
    const seen = new Set();
    for (const hit of raycaster.intersectObjects(store.group.children, false)) {
      const id = hit.object.visible ? store.idAt(hit.object, hit.batchId) : undefined;
      if (id === undefined || seen.has(id)) continue;
      seen.add(id);
      found.push({ id, kind: kindOf(id) });
    }
    return found;
  }

  // --- Window and crossing ---

  const view = new THREE.Matrix4();
  const place = new THREE.Matrix4();
  const bounds = new THREE.Box3();
  const point = new THREE.Vector3();
  const corner = new THREE.Vector3();

  /** Where a point of the camera's space (`at`) is on the screen of `rect`: [x, y]. */
  function toScreen(at, rect) {
    point.copy(at).applyMatrix4(camera.projectionMatrix);
    return [rect.left + ((point.x + 1) / 2) * rect.width, rect.top + ((1 - point.y) / 2) * rect.height];
  }

  /**
   * Where element `id`'s boxes lie on the screen of `rect`, or null when a corner of one is not in
   * front of the camera's near plane (its picture there is not the box's corners').
   */
  function screenBounds(id, rect) {
    const near = -camera.near;
    const seen = { left: Infinity, right: -Infinity, top: Infinity, bottom: -Infinity };
    for (const slot of store.slots(id)) {
      slot.mesh.getBoundingBoxAt(slot.geometry, bounds);
      slot.mesh.getMatrixAt(slot.instance, place).premultiply(slot.mesh.matrixWorld).premultiply(view);
      for (let k = 0; k < 8; k += 1) {
        const at = corner
          .set(k & 1 ? bounds.max.x : bounds.min.x, k & 2 ? bounds.max.y : bounds.min.y, k & 4 ? bounds.max.z : bounds.min.z)
          .applyMatrix4(place);
        if (at.z > near) return null;
        const [x, y] = toScreen(at, rect);
        seen.left = Math.min(seen.left, x);
        seen.right = Math.max(seen.right, x);
        seen.top = Math.min(seen.top, y);
        seen.bottom = Math.max(seen.bottom, y);
      }
    }
    return seen;
  }

  /** A triangle's corners (in the camera's space) less what lies behind the near plane: a polygon, maybe empty. */
  function inFront(corners) {
    const near = -camera.near;
    const kept = [];
    for (let i = 0; i < corners.length; i += 1) {
      const [a, b] = [corners[i], corners[(i + 1) % corners.length]];
      const [aIn, bIn] = [a.z <= near, b.z <= near];
      if (aIn) kept.push(a.clone());
      if (aIn !== bIn) kept.push(new THREE.Vector3().lerpVectors(a, b, (near - a.z) / (b.z - a.z)));
    }
    return kept;
  }

  /** Whether every corner element `id` is drawn with is in front of the camera and inside `area`. */
  function wholly(id, area, rect) {
    let out = false;
    store.triangles(id, (...corners) => {
      for (const at of corners) {
        at.applyMatrix4(view);
        const [x, y] = toScreen(at, rect);
        if (at.z > -camera.near || x < area.left || x > area.right || y < area.top || y > area.bottom) out = true;
      }
      return out;
    });
    return !out;
  }

  /** Whether any triangle element `id` is drawn with touches `area`, as far as it is in front of the camera. */
  function touches(id, area, rect) {
    let hit = false;
    store.triangles(id, (...corners) => {
      for (const at of corners) at.applyMatrix4(view);
      const kept = inFront(corners);
      hit = kept.length > 0 && polygonMeets(kept.map((at) => toScreen(at, rect)), area);
      return hit;
    });
    return hit;
  }

  /** What a box chooses: a window, each element wholly inside it; a crossing, each it touches. ID to kind. */
  function inBox(area, crossing) {
    const rect = canvas.getBoundingClientRect();
    camera.updateMatrixWorld();
    store.group.updateMatrixWorld(true);
    view.copy(camera.matrixWorldInverse);
    const found = new Map();
    for (const id of store.ids()) {
      const seen = screenBounds(id, rect);
      if (seen && !meets(area, seen)) continue;
      const chosen = seen && within(area, seen) ? true : crossing ? touches(id, area, rect) : wholly(id, area, rect);
      if (chosen) found.set(id, kindOf(id));
    }
    return found;
  }

  /** The box being drawn, over the view: solid for a window, dashed for a crossing. */
  const outline = document.createElement('div');
  outline.className = 'sel-box';
  outline.hidden = true;
  outline.style.cssText =
    'position:absolute;z-index:2;pointer-events:none;border:1px solid var(--app-strong);background:color-mix(in srgb, var(--app) 8%, transparent)';
  box.append(outline);
  function showBox(from, to) {
    const at = box.getBoundingClientRect();
    const crossing = to.x < from.x;
    outline.classList.toggle('crossing', crossing);
    outline.classList.toggle('window', !crossing);
    outline.style.borderStyle = crossing ? 'dashed' : 'solid';
    outline.style.left = `${Math.min(from.x, to.x) - at.left - box.clientLeft}px`;
    outline.style.top = `${Math.min(from.y, to.y) - at.top - box.clientTop}px`;
    outline.style.width = `${Math.abs(to.x - from.x)}px`;
    outline.style.height = `${Math.abs(to.y - from.y)}px`;
    outline.hidden = false;
  }

  // --- What is under the pointer: lit, named, and offered by Tab ---

  /** Names what is lit, `ids`, if it is still lit when the words come. */
  async function name(ids) {
    const words = await wordsOf(ids, kindOf(ids[0]));
    if (same(ids, lit)) nameInStatus(words, box);
  }

  /** Lights `ids`, and nothing else; once the pointer rests on them they are named. */
  function light(ids) {
    if (same(ids, lit)) return;
    lit = ids;
    draw();
    clearTimeout(resting);
    nameInStatus(null, box);
    if (ids.length) resting = setTimeout(() => name(ids), REST_MS);
  }

  /** Lights what is under the pointer, looked for once a frame however often the pointer moves. */
  function look() {
    if (looking) return;
    looking = true;
    requestAnimationFrame(() => {
      looking = false;
      if (!pointer || tabbing) return;
      const [nearest] = along(pointer.x, pointer.y);
      light(nearest ? [nearest.id] : []);
    });
  }

  /** The pointer over the page: over the view, what is under it is lit, unless Tab is offering something there. */
  function hover(event) {
    if (event.target !== canvas || !choosing()) {
      if (pointer) {
        pointer = null;
        tabbing = null;
        light([]);
      }
      return;
    }
    // While a button turns or pans the view, what was lit stays lit: nothing is looked for.
    if (event.buttons) return;
    pointer = { x: event.clientX, y: event.clientY };
    if (tabbing && Math.hypot(pointer.x - tabbing.at.x, pointer.y - tabbing.at.y) <= DRAG_PX) return;
    tabbing = null;
    look();
  }

  // Tab over the view, while no control has the keyboard (a control keeps Tab to move on from it).
  document.addEventListener('keydown', (event) => {
    if (event.key !== 'Tab' || event.ctrlKey || event.altKey || event.metaKey || !pointer || !choosing()) return;
    const free = event.target === document.body || event.target === document.documentElement || box.contains(event.target);
    if (!free || canvas.offsetParent === null) return;
    event.preventDefault();
    if (!tabbing) {
      const list = offersOf(along(pointer.x, pointer.y));
      if (!list.length) return;
      tabbing = { at: pointer, list, index: 0 };
    }
    const n = tabbing.list.length;
    tabbing.index = (tabbing.index + (event.shiftKey ? n - 1 : 1)) % n;
    const offered = tabbing.list[tabbing.index];
    // The one the offer is led by first, so the status bar names it.
    const ids = [offered.primary, ...[...offered.kinds.keys()].filter((id) => id !== offered.primary)];
    light(ids);
    clearTimeout(resting);
    name(ids);
  });

  // --- Clicks and boxes ---

  canvas.addEventListener('pointerdown', (event) => {
    if (event.button !== 0 || !choosing()) return;
    const mode = event.shiftKey ? 'remove' : event.ctrlKey || event.metaKey ? 'add' : 'replace';
    const near = tabbing && Math.hypot(event.clientX - tabbing.at.x, event.clientY - tabbing.at.y) <= DRAG_PX;
    press = { x: event.clientX, y: event.clientY, mode, offered: near ? tabbing.list[tabbing.index] : null, boxes: event.pointerType !== 'touch', dragged: false };
    tabbing = null;
  });
  canvas.addEventListener('pointerleave', () => {
    if (!press && pointer) {
      pointer = null;
      tabbing = null;
      light([]);
    }
  });
  window.addEventListener('pointermove', (event) => {
    if (!press) {
      hover(event);
      return;
    }
    // The button is up: the press ended where this page did not hear it, so it chooses nothing.
    if (!(event.buttons & 1)) {
      press = null;
      outline.hidden = true;
      hover(event);
      return;
    }
    if (!press.dragged && Math.hypot(event.clientX - press.x, event.clientY - press.y) < DRAG_PX) return;
    press.dragged = true;
    if (press.boxes) showBox(press, { x: event.clientX, y: event.clientY });
  });
  window.addEventListener('pointerup', (event) => {
    const done = press;
    press = null;
    if (!done) return;
    outline.hidden = true;
    if (done.dragged) {
      // A finger's drag turned the view; a mouse's drew a box.
      if (done.boxes) changeBy(done.mode, inBox(rectOf(done, { x: event.clientX, y: event.clientY }), event.clientX < done.x), S.sel);
      return;
    }
    const [nearest] = done.offered ? [] : along(done.x, done.y);
    const hit = done.offered ?? (nearest && { kinds: new Map([[nearest.id, nearest.kind]]), primary: nearest.id });
    if (hit) changeBy(done.mode, hit.kinds, hit.primary);
    // A click on nothing lets go of everything; with a key held it keeps the selection.
    else if (done.mode === 'replace' && selected().length) changeBy('replace', new Map(), null);
  });
  window.addEventListener('pointercancel', () => {
    press = null;
    outline.hidden = true;
  });

  // Before each frame: what is lit in the highlight's colour, what is chosen in the selection's (a
  // click shows at once what it chose, under the pointer as it is).
  register.steps3d({
    id: 'chosen',
    order: 20,
    step: () => {
      const colours = new Map();
      if (choosing()) for (const id of lit) colours.set(id, LIT);
      for (const id of selected()) colours.set(id, CHOSEN);
      store.tint(colours);
    },
  });
}
