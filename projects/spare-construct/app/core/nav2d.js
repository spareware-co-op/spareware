// Navigation in the 2D views (plan job 11.1b). The mouse wheel zooms a 2D view about the point under
// the cursor, and that point stays under the cursor; a drag with the middle button held pans it by the
// amount dragged; a double click of the middle button zooms it to fit; a touchpad pinch zooms it about
// the point between the fingers; and each view tab keeps its own zoom and place, so a tab gone back to
// shows what it showed when it was left. The zoom buttons (Zoom in, Zoom out, Zoom to fit) come through
// here too, so they and the wheel move one and the same zoom.
//
// Where a 2D view looks is the demo's one model of it, and nothing here adds another: `S.zoom`, how
// many times nearer than zoomed to fit (1), and `S.zc`, the point at the middle of the view (null: the
// middle of the box zoom to fit shows). A view draws its viewBox from those two over its own fit box
// (the plan pane: the demo's `viewBox(S.view)` over `VB[S.view]`). This module changes those two only,
// sets the drawing's viewBox from the view's own `box()` at once (so the next event reads the drawing
// as it now is, without waiting for a redraw), and keeps a copy of them for each open view tab (`OPEN`,
// by the tab's `curView()` name).
//
// A 2D view registers itself (register.views2d, core/registry.js), and that is all a new one needs.
// The plan pane registers in core/plan.js: whatever it shows is navigated so, a floor plan, a model
// view, an area plan, a section or an elevation. A 2D view with a pane of its own registers its own.
//
// A notch of a mouse wheel is one press of Zoom in or Zoom out (STEP). A pinch comes as a wheel with
// the Ctrl key and follows the fingers: a delta of d scales by e^(-d/100), the scale Chromium-based
// browsers send a pinch at. One event moves at most a few steps (a pinch's at most one), so a wheel
// spun hard, or a mouse wheel turned with Ctrl held, does not leap.
//
// The maths are plain functions of a place ({ zoom, zc }), the fit box and a point, and touch nothing
// of the page; tests/browser/check_nav2d.mjs runs them in Node. `takeOverNavigation()` joins them to
// the page, once, when the frame is taken over (core/frame.js).

import { entries } from './registry.js';

/** One press of Zoom in or Zoom out, and one notch of a mouse wheel. */
const STEP = 1.4;
/** How near a view zooms: in to a hundred times nearer than zoomed to fit, out to a quarter of it. */
const NEAREST = 100;
const FARTHEST = 0.25;
/** Zoomed to fit, as the demo writes it. */
const FIT = Object.freeze({ zoom: 1, zc: null });
/** A wheel's delta in pixels, for one given in lines and in pages: a mouse wheel's notch is 3 lines. */
const LINE_PX = 100 / 3;
const PAGE_PX = 300;
/** The most steps one wheel event zooms by; a pinch's event (Ctrl held) at most one. */
const MOST_STEPS = 3;
/** A middle press that moves less than this many pixels is a click; two clicks within DOUBLE_MS and
 *  DOUBLE_PX of each other are a double click. */
const CLICK_PX = 4;
const DOUBLE_MS = 500;
const DOUBLE_PX = 8;

const clamp = (zoom) => Math.min(NEAREST, Math.max(FARTHEST, zoom));
/** A zoom to 12 figures, so a step in and a step out come back to the zoom they began at, exactly. */
const tidy = (zoom) => Number(zoom.toPrecision(12));
/** The middle of the box zoom to fit shows. */
const fitMiddle = (fit) => [fit[0] + fit[2] / 2, fit[1] + fit[3] / 2];

/** The point at the middle of what a view shows: its own, or the middle of its fit box. */
function middleOf(place, fit) {
  return place.zc ? [place.zc[0], place.zc[1]] : fitMiddle(fit);
}

/** A place whose middle is the fit box's own keeps no middle of its own (null), as the demo writes it. */
function settled(zoom, [x, y], fit) {
  const [fx, fy] = fitMiddle(fit);
  return { zoom, zc: x === fx && y === fy ? null : [x, y] };
}

/**
 * The place after zooming by `factor` (above 1 nearer) about `point`, in the view's own units: the
 * point stays where it is on screen. With preserveAspectRatio's "xMidYMid meet" the middle of the
 * viewBox is drawn at the middle of the drawing, at a scale `zoom` times the fit's, so a point p is
 * drawn (p - zc) * zoom * k from the drawing's middle; keeping that the same for the new zoom gives
 * zc' = p + (zc - p) * zoom / zoom'. The zoom is held between FARTHEST and NEAREST; at either end the
 * place is as it was.
 */
function zoomAbout(place, fit, point, factor) {
  const zoom = tidy(clamp(place.zoom * factor));
  if (!Number.isFinite(zoom) || zoom === place.zoom) return place;
  const [cx, cy] = middleOf(place, fit);
  const keep = place.zoom / zoom;
  return settled(zoom, [point[0] + (cx - point[0]) * keep, point[1] + (cy - point[1]) * keep], fit);
}

/** The place after the drawing is moved by [dx, dy], in the view's own units: what was under a point
 *  on screen is now that far along from it. */
function panBy(place, fit, dx, dy) {
  const [cx, cy] = middleOf(place, fit);
  return settled(place.zoom, [cx - dx, cy - dy], fit);
}

/** How much a wheel event zooms by: above 1 nearer, below 1 farther, 1 not at all. */
function wheelFactor({ deltaY, deltaMode, ctrlKey }) {
  const px = deltaY * (deltaMode === 1 ? LINE_PX : deltaMode === 2 ? PAGE_PX : 1);
  if (!Number.isFinite(px)) return 1;
  const most = Math.log(STEP) * (ctrlKey ? 1 : MOST_STEPS);
  const by = ctrlKey ? -px / 100 : (-px / 100) * Math.log(STEP);
  return Math.exp(Math.max(-most, Math.min(most, by)));
}

/** What the view bar says of a place: zoomed to fit, or how near as a percentage. */
const zoomWords = (place) => (place.zoom === 1 && !place.zc ? 'Zoomed to fit' : `${Math.round(place.zoom * 100)}%`);

/**
 * The place to show when the tab `tab` is shown, the place being `now` (what S.zoom and S.zc hold as
 * the opening left them): on the tab that was shown (`last`), `now`, as it changed there; on a tab
 * gone back to, the place it was left at (`kept`, by tab); on a tab opened anew, zoomed to fit.
 */
function placeOnArrival(kept, last, tab, now) {
  if (tab === last) return now;
  return kept.get(tab) ?? FIT;
}

/** Whether two presses (each { at, x, y }: when, in ms, and where on screen) make a double click. */
const doubled = (first, second) =>
  Boolean(first) && second.at - first.at < DOUBLE_MS && Math.hypot(second.x - first.x, second.y - first.y) < DOUBLE_PX;

// --- On the page ---

/** The 2D view on screen, or null. */
const shown = () => entries('views2d').find((view) => view.shows()) ?? null;
/** The place shown now, as the demo holds it. */
const placeNow = () => ({ zoom: S.zoom || 1, zc: S.zc ?? null });
/** Each open view tab's place, by its curView() name, and the tab shown at the last refresh. */
const kept = new Map();
let lastTab = null;
const bound = new WeakSet();
/** The middle-button drag going on: { view, id, from, last, far } (screen pixels). */
let pan = null;
/** The last middle click: { at, x, y }. */
let lastClick = null;

/** Where the screen point (x, y) is in the drawing's own units, or null while it is not drawn. */
function inDrawing(svg, x, y) {
  const ctm = svg?.getScreenCTM();
  if (!ctm) return null;
  const at = new DOMPoint(x, y).matrixTransform(ctm.inverse());
  return [at.x, at.y];
}

/** Shows `place` in `view`: the demo's zoom and middle, the tab's copy, the drawing's viewBox, the view bar's words. */
function show(view, place) {
  S.zoom = place.zoom;
  S.zc = place.zc;
  kept.set(curView(), { zoom: place.zoom, zc: place.zc });
  view.svg()?.setAttribute('viewBox', view.box());
  renderVbar();
}

/** A tab is shown (each refresh, before it draws): the place it keeps, or fit for one opened anew. */
function arrived() {
  const tab = curView();
  for (const name of [...kept.keys()]) if (!OPEN.includes(name)) kept.delete(name);
  if (shown()) {
    const place = placeOnArrival(kept, lastTab, tab, placeNow());
    S.zoom = place.zoom;
    S.zc = place.zc;
    kept.set(tab, { zoom: place.zoom, zc: place.zc });
  }
  lastTab = tab;
}

/** The view under a host's event, with its drawing, or null when another view or none is shown. */
function viewOn(host) {
  const view = shown();
  return view && view.host() === host && view.svg() ? view : null;
}

/** The wheel, the middle button and a pinch, heard on a view's host, which is never replaced. */
function watch(host) {
  bound.add(host);
  host.addEventListener(
    'wheel',
    (event) => {
      const view = viewOn(host);
      if (!view) return;
      // Not the page's scroll, nor (with Ctrl, as a pinch comes) the browser's own zoom.
      event.preventDefault();
      const at = inDrawing(view.svg(), event.clientX, event.clientY);
      const factor = wheelFactor(event);
      if (at && factor !== 1) show(view, zoomAbout(placeNow(), view.fit(), at, factor));
    },
    { passive: false },
  );
  // A middle press is a pan, never the browser's own scrolling by the middle button, nor a paste.
  for (const kind of ['mousedown', 'auxclick']) {
    host.addEventListener(kind, (event) => {
      if (event.button === 1) event.preventDefault();
    });
  }
  host.addEventListener('pointerdown', (event) => {
    if (event.button !== 1) return;
    const view = viewOn(host);
    if (!view) return;
    event.preventDefault();
    const at = [event.clientX, event.clientY];
    pan = { view, id: event.pointerId, from: at, last: at, far: 0 };
    try {
      host.setPointerCapture(event.pointerId);
    } catch {
      // A pointer the browser no longer has: the drag goes on while it stays over the view.
    }
  });
  host.addEventListener('pointermove', (event) => {
    if (!pan || event.pointerId !== pan.id) return;
    if (!(event.buttons & 4)) {
      // The middle button was let go of where this host did not hear it: the drag is over.
      pan = null;
      lastClick = null;
      return;
    }
    const svg = pan.view.svg();
    // Both points through the drawing as it is now: the drawing moves by what lay between them.
    const from = inDrawing(svg, ...pan.last);
    const to = inDrawing(svg, event.clientX, event.clientY);
    pan.last = [event.clientX, event.clientY];
    pan.far = Math.max(pan.far, Math.hypot(event.clientX - pan.from[0], event.clientY - pan.from[1]));
    if (from && to) show(pan.view, panBy(placeNow(), pan.view.fit(), to[0] - from[0], to[1] - from[1]));
  });
  const end = (event, cancelled) => {
    if (!pan || event.pointerId !== pan.id) return;
    const { view, far } = pan;
    pan = null;
    if (cancelled || far >= CLICK_PX) {
      lastClick = null;
      return;
    }
    const click = { at: performance.now(), x: event.clientX, y: event.clientY };
    if (doubled(lastClick, click)) {
      lastClick = null;
      show(view, FIT);
    } else lastClick = click;
  };
  host.addEventListener('pointerup', (event) => end(event, false));
  host.addEventListener('pointercancel', (event) => end(event, true));
}

/**
 * Joins navigation to the page, once, when the frame is taken over: every refresh first shows the
 * shown tab's own place and then listens on the shown view's host; the zoom buttons zoom about the
 * view's middle (Zoom to fit shows the fit box); and the view bar says the zoom as it now is.
 */
function takeOverNavigation() {
  const refreshPage = refresh;
  refresh = () => {
    arrived();
    refreshPage();
    const host = shown()?.host();
    if (host && !bound.has(host)) watch(host);
  };
  ACT.zoom = (button) => {
    const view = shown();
    if (!view) return;
    const place = placeNow();
    const by = button.dataset.a === 'in' ? STEP : 1 / STEP;
    show(view, button.dataset.a === 'fit' ? FIT : zoomAbout(place, view.fit(), middleOf(place, view.fit()), by));
  };
  // The demo's bar says "Zoomed to fit" for any zoom up to 1; here a view zooms out past its fit
  // and pans, so its words are the place's own.
  const drawBar = renderVbar;
  renderVbar = () => {
    drawBar();
    if (!shown()) return;
    const said = $('#vbar')?.lastElementChild;
    if (said?.localName === 'span' && /^(Zoomed to fit|\d+%)$/.test(said.textContent)) said.textContent = zoomWords(placeNow());
  };
}

export {
  FARTHEST, FIT, NEAREST, STEP, doubled, middleOf, panBy, placeOnArrival, takeOverNavigation, wheelFactor,
  zoomAbout, zoomWords,
};
