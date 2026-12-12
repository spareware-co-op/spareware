// Navigation in the 2D views (plan job 11.1b; construct-standard 01-the-page.md, section 2). The mouse
// wheel zooms a 2D view about the point under the cursor, and that point stays under the cursor. A drag
// with the middle button held pans it by the amount dragged; with Ctrl held as well it zooms smoothly
// about the point pressed (up nearer, down farther); with Shift held it does nothing (Shift and the
// middle button turn a 3D view). A double click of the middle button zooms it to fit. A touchpad pinch
// zooms it about the point between the fingers. The zoom buttons (Zoom in, Zoom out, Zoom to fit) come
// through here too, so they and the wheel move one and the same zoom. The shortcuts (core/shortcuts.js):
// ZF, ZE and ZX zoom to fit; ZA zooms every open view to fit; ZR and ZZ zoom to a box dragged, or to the box
// between two corners clicked, and Esc stops it; ZO and ZV zoom out by two; ZP and ZC go back to the previous
// pan or zoom. Each view tab keeps its own zoom and place, while it is open and when it is opened again
// (until the page is loaded again), and its own way back.
//
// Where a 2D view looks is the demo's one model of it, and nothing here adds another: `S.zoom`, how
// many times nearer than zoomed to fit (1), and `S.zc`, the point at the middle of the view (null: the
// middle of the box zoom to fit shows). A view draws its viewBox from those two over its own fit box
// (the plan pane: the demo's `viewBox(S.view)` over `VB[S.view]`). This module changes those two only,
// keeps a copy of them for each view tab (by the tab's `curView()` name), and sets the drawing's
// viewBox from the view's own `box()` in the next frame, once however many wheel turns and pointer
// moves came in it, changing only the view bar's words of how near (the bar is not built again). The
// point under the cursor is worked out from the place shown (pointIn), so the next event moves on
// from where the last left the view, drawn or not yet. Zooming never changes a view's scale.
//
// A 2D view registers itself (register.views2d, core/registry.js), and that is all a new one needs.
// The plan pane registers in core/plan.js: whatever it shows is navigated so, a floor plan, a model
// view, an area plan, a section or an elevation. A 2D view with a pane of its own registers its own.
//
// A notch of a mouse wheel zooms by NOTCH (1.15, read from the real program), however many pixels the
// browser says it is: that number differs by browser, by system and by the page's own zoom, so a
// notch is counted, not measured. A touchpad's two-finger scroll pans the view by the amount the
// fingers moved, and a pinch zooms it about the point between the fingers (01-the-page.md, section
// 2). Which is which (wheelIntent): a wheel event with Ctrl held is a pinch (browsers send a pinch so,
// and a mouse wheel turned with Ctrl held zooms too, a notch at most); one counted in lines or pages is a mouse wheel;
// one in pixels is a mouse wheel when it says it is whole notches (wheelDeltaY a multiple of 120 that
// is not three times the pixels, as a touchpad's is in the browsers that give it) or, in a browser
// that does not give wheelDeltaY, when it is a large up-and-down step with nothing sideways; anything
// else in pixels is a touchpad's scroll. A pinch's delta d scales by e^(-d/100), the scale
// Chromium-based browsers send a pinch at, at most one notch an event; a browser that sends a pinch as
// gesture events (gesturestart, gesturechange) instead gives the scale itself. One event zooms at most
// MOST_STEPS notches, so a wheel spun hard does not leap. A Ctrl and middle-button drag zooms about the
// middle of the view, not the point pressed: down nearer, up farther, by DRAG_PER_100_PX for every 100
// pixels (01-the-page.md, section 2).
//
// Previous pan or zoom goes back one move at a time: a press of a button or a shortcut is one move, a
// drag is one however long it lasts, and turns of the wheel are one while each comes within
// WHEEL_RUN_MS of the last.
//
// The maths are plain functions of a place ({ zoom, zc }), the fit box and a point, and touch nothing
// of the page; tests/browser/check_nav2d.mjs runs them in Node. `takeOverNavigation()` joins them to
// the page, once, when the frame is taken over (core/frame.js); the shortcuts register below.

import { entries, register } from './registry.js';

/** One press of Zoom in or Zoom out. The standard does not say how far a press zooms (to confirm). */
const STEP = 1.4;
/** One notch of a mouse wheel: forward shows 1/1.15 as much, back the same, so a notch each way puts
 *  the view back exactly (01-the-page.md, section 2, read from the real program). */
const NOTCH = 1.15;
/** How near a view zooms: in to a hundred times nearer than zoomed to fit, out to a quarter of it. */
const NEAREST = 100;
const FARTHEST = 0.25;
/** Zoomed to fit, as the demo writes it. */
const FIT = Object.freeze({ zoom: 1, zc: null });
/** A mouse wheel's notch is 3 lines, and a page is 3 notches; in pixels, wheelDeltaY gives 120 a notch. */
const NOTCH_LINES = 3;
const NOTCH_WHEEL_DELTA = 120;
/** In a browser that gives no wheelDeltaY, an up-and-down step in pixels this large or larger, with
 *  nothing sideways, is a mouse wheel's notch (a notch is 100 pixels at the page's own size, 50 at
 *  twice it); a touchpad's scroll comes as many smaller steps. */
const NOTCH_PX = 50;
/** The most notches one wheel event zooms by; a pinch's event at most one notch. */
const MOST_STEPS = 3;
/** A middle press that moves less than this many pixels is a click; two clicks within DOUBLE_MS and
 *  DOUBLE_PX of each other are a double click. A press for ZR that moves less is a corner clicked. */
const CLICK_PX = 4;
const DOUBLE_MS = 500;
const DOUBLE_PX = 8;
/** A drag with Ctrl and the middle button held: 100 pixels down zooms this many times nearer, 100 up as
 *  many farther, on an exponential scale (200 pixels, 1.2725 squared). Read from the real program in a
 *  view 820 pixels tall; whether the rate follows the view's height was not read, so it is kept per
 *  pixel, the same in a view of any size. */
const DRAG_PER_100_PX = 1.2725;
/** Turns of the wheel closer together than this are one move, for Previous pan or zoom. */
const WHEEL_RUN_MS = 500;
/** How many moves Previous pan or zoom can go back in a view. */
const MOST_BACK = 50;
/** What the status bar says while a box to zoom to is being chosen (ZR). */
const REGION_WORDS = 'Zoom in region: drag a box round what you want to see, or click its two corners. Esc stops.';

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

/**
 * The place that shows the box between the corners `a` and `b` (in the view's own units) whole and as
 * large as the drawing, W by H pixels (`size`), lets it, its middle at the middle of the view (ZR).
 * With "meet", zoomed to fit draws k = min(W / fit width, H / fit height) pixels to a unit, and zoom z
 * draws z times that, about the middle; the drawing then shows W / (z k) units across and H / (z k)
 * down, so the box is whole for z up to min(W / (k w), H / (k h)), and reaches across the drawing one
 * way at that zoom. Held between FARTHEST and NEAREST. Null for a box, or a drawing, with no width or
 * no height.
 */
function placeForBox(fit, a, b, [W, H]) {
  const w = Math.abs(b[0] - a[0]);
  const h = Math.abs(b[1] - a[1]);
  if (!(w > 0 && h > 0 && W > 0 && H > 0) || !Number.isFinite(w + h + W + H)) return null;
  const k = Math.min(W / fit[2], H / fit[3]);
  return settled(tidy(clamp(Math.min(W / (k * w), H / (k * h)))), [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], fit);
}

/**
 * The place that shows what `place` showed over the fit box `from`, now that the view's fit box is
 * `to` (a section's picture came, or an edit changed its size), in a drawing W by H pixels (`size`):
 * the same point at the middle, in the view's own units, and the same magnification, pixels to a unit.
 * Zoomed to fit draws k = min(W / width, H / height) pixels to a unit, so zoom z over `from` is
 * z k_from, and over `to` it is z' k_to: z' = z k_from / k_to, held between FARTHEST and NEAREST. A
 * place zoomed to fit stays zoomed to fit, to the new box. With no size (the drawing not on screen)
 * the drawing is taken to have the new box's shape.
 */
function refit(place, from, to, [W, H] = []) {
  if (samePlace(place, FIT)) return FIT;
  const [w, h] = W > 0 && H > 0 && Number.isFinite(W + H) ? [W, H] : [to[2], to[3]];
  const scale = (box) => Math.min(w / box[2], h / box[3]);
  const zoom = tidy(clamp((place.zoom * scale(from)) / scale(to)));
  if (!Number.isFinite(zoom)) return place;
  return settled(zoom, middleOf(place, from), to);
}

/** Whether two fit boxes are the same box. */
const sameFit = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);

/**
 * What a wheel event asks of a 2D view: { zoom: factor } (above 1 nearer), { pan: [dx, dy] } (the
 * drawing moves that many screen pixels right and down), or null for nothing. The header says how a
 * mouse wheel, a touchpad's scroll and a pinch are told apart.
 */
function wheelIntent({ deltaX, deltaY, deltaMode, ctrlKey, wheelDeltaY }) {
  const dx = Number.isFinite(deltaX) ? deltaX : 0;
  const dy = Number.isFinite(deltaY) ? deltaY : 0;
  if (ctrlKey) {
    // A pinch, or a mouse wheel turned with Ctrl held: e^(-d/100), at most a notch an event, so a
    // wheel's notch with Ctrl zooms as one without it. (A browser may say a small pinch step is whole
    // notches, wheelDeltaY 120, so that cannot tell the two apart here.)
    if (!dy || deltaMode !== 0) return dy ? { zoom: NOTCH ** -Math.sign(dy) } : null;
    const most = Math.log(NOTCH);
    return { zoom: Math.exp(Math.max(-most, Math.min(most, -dy / 100))) };
  }
  const notchesOf = (count) => {
    const notches = Math.min(MOST_STEPS, Math.max(1, Math.round(Math.abs(count))));
    return { zoom: NOTCH ** (-Math.sign(dy) * notches) };
  };
  if (deltaMode === 1) return dy ? notchesOf(dy / NOTCH_LINES) : null;
  if (deltaMode === 2) return dy ? notchesOf(dy * NOTCH_LINES) : null;
  if (deltaMode !== 0 && deltaMode !== undefined) return null;
  const given = Number.isFinite(wheelDeltaY) && wheelDeltaY !== 0;
  const notched = given
    ? wheelDeltaY % NOTCH_WHEEL_DELTA === 0 && Math.abs(wheelDeltaY + 3 * dy) > 0.5 && dy !== 0
    : dx === 0 && Math.abs(dy) >= NOTCH_PX;
  if (notched) return notchesOf(given ? wheelDeltaY / NOTCH_WHEEL_DELTA : dy / (2 * NOTCH_PX));
  return dx || dy ? { pan: [-dx, -dy] } : null;
}

/** How much a pinch given as gesture events zooms by, from the scale at the last event to this one's
 *  (each the fingers' distance over their distance when the pinch began), or 1 for a scale that is not one. */
const gestureFactor = (last, scale) => (last > 0 && scale > 0 && Number.isFinite(scale / last) ? scale / last : 1);

/** How much a drag with Ctrl and the middle button held zooms by for `dy` pixels down the screen:
 *  DRAG_PER_100_PX nearer for every 100 pixels down, as much farther for every 100 up. */
const dragFactor = (dy) => (Number.isFinite(dy) ? DRAG_PER_100_PX ** (dy / 100) : 1);

/** What the view bar says of a place: zoomed to fit, or how near as a percentage. */
const zoomWords = (place) => (place.zoom === 1 && !place.zc ? 'Zoomed to fit' : `${Math.round(place.zoom * 100)}%`);

/**
 * The place to show when the tab `tab` is shown: the place it was left at (`kept`, by tab), or zoomed
 * to fit on one never shown. Whatever the opening of the tab did to the demo's zoom is not used: the
 * demo zooms to fit when the open view is clicked again in the browser, when another discipline is
 * chosen and when another discipline's tool is, and none of those moves the view (01-the-page.md,
 * section 2: each view keeps its own zoom and place). Only this module moves a 2D view, and it keeps
 * `kept` as it does.
 */
function placeOnArrival(kept, tab) {
  return kept.get(tab) ?? FIT;
}

/** Whether two places are the same place. */
const samePlace = (a, b) =>
  a.zoom === b.zoom && (a.zc === b.zc || (Boolean(a.zc) && Boolean(b.zc) && a.zc[0] === b.zc[0] && a.zc[1] === b.zc[1]));

/**
 * Whether a move (`next`, { tab, run, at }: the view tab, what it is part of, when in ms) goes on from
 * the move before (`last`) as one move for Previous pan or zoom: in the same tab and the same run, a
 * drag's own name (however long it lasts) or 'wheel' (while each turn comes within WHEEL_RUN_MS of the
 * last). A move with no run is a move of its own.
 */
const goesOn = (last, next) =>
  Boolean(last) &&
  next.run !== undefined &&
  last.tab === next.tab &&
  last.run === next.run &&
  (next.run !== 'wheel' || next.at - last.at < WHEEL_RUN_MS);

/** A view's places before this one, oldest first, after it moved on from `from`: the last MOST_BACK. */
const movedFrom = (back, from) => [...back, from].slice(-MOST_BACK);

/** Whether two presses (each { at, x, y }: when, in ms, and where on screen) make a double click. */
const doubled = (first, second) =>
  Boolean(first) && second.at - first.at < DOUBLE_MS && Math.hypot(second.x - first.x, second.y - first.y) < DOUBLE_PX;

/** The last two presses on the page, oldest first, after `press`: each the host of the view ZR took it
 *  on, or null for a press ZR did not take. A double click is made of the last two presses. */
const pressedLast = (presses, press) => [...presses, press].slice(-2);

/** The host of the view ZR took one of the last two presses on, or null: a double click made of a
 *  press ZR took is ZR's, however long the press was held (the browser counts the two clicks from
 *  when they were pressed, so the time since the press is no test). */
const regionDouble = (presses) => presses.slice(-2).find(Boolean) ?? null;

// --- On the page ---

/** The 2D view on screen, or null. */
const shown = () => entries('views2d').find((view) => view.shows()) ?? null;
/** The place shown now, as the demo holds it. */
const placeNow = () => ({ zoom: S.zoom || 1, zc: S.zc ?? null });
/** Each view tab's place and the places it was at before (for Previous pan or zoom), by its curView()
 *  name, kept when the tab is closed so the view opens again where it was. */
const kept = new Map();
const trails = new Map();
/** The fit box each view tab's place was last shown over, by its curView() name. */
const fits = new Map();
/** The last move ({ tab, run, at }), which the next may go on from. */
let lastMove = null;
const bound = new WeakSet();
/** The middle-button drag going on: { view, id, run, zooms, about, from, last, far } (screen pixels). */
let pan = null;
let drags = 0;
/** The last middle click: { at, x, y }. */
let lastClick = null;
/** A box to zoom to being chosen (ZR): { view, tab, from, pressed, id, box }, `from` its first corner
 *  on screen once pressed or clicked, `pressed` while the button that pressed it is down. */
let region = null;
/** A press for ZR was heard: the click that follows it is not the view's. */
let swallowClick = false;
/** The last two presses (pressedLast): a double click made of a press ZR took is not the view's. */
let presses = [];

/** Where the screen point (x, y) is in the drawing's own units, or null while it is not drawn: the
 *  point under it in the place shown now (S.zoom, S.zc), even before the frame that draws that place. */
function inDrawing(view, x, y) {
  const rect = view.svg()?.getBoundingClientRect();
  const box = String(view.box()).split(/\s+/).map(Number);
  return rect ? pointIn(box, [rect.left, rect.top, rect.width, rect.height], x, y) : null;
}

/** The point of a viewBox (`box`: x, y, width, height) drawn "xMidYMid meet" in `rect` (left, top,
 *  width, height, screen pixels) that is under the screen point (x, y), or null for an empty one. */
function pointIn(box, [left, top, W, H], x, y) {
  if (box.length !== 4 || !box.every(Number.isFinite) || !(box[2] > 0 && box[3] > 0 && W > 0 && H > 0)) return null;
  const k = Math.min(W / box[2], H / box[3]);
  return [box[0] + (x - left - (W - box[2] * k) / 2) / k, box[1] + (y - top - (H - box[3] * k) / 2) / k];
}

/** The view whose drawing waits for the next frame, or null: moves within one frame draw once. */
let framed = null;

/** Draws the place shown now in `framed`: its viewBox, and the view bar's words of how near, no more. */
function paint() {
  const view = framed;
  framed = null;
  if (!view || view !== shown()) return;
  view.svg()?.setAttribute('viewBox', view.box());
  const said = $('#vbar')?.lastElementChild;
  if (said?.localName === 'span' && /^(Zoomed to fit|\d+%)$/.test(said.textContent)) said.textContent = zoomWords(placeNow());
}

/** Shows `place` in `view`: the demo's zoom and middle and the tab's copy at once, so the next event
 *  moves on from it; the drawing in the next frame, once however many moves come before it. */
function show(view, place) {
  S.zoom = place.zoom;
  S.zc = place.zc;
  kept.set(curView(), { zoom: place.zoom, zc: place.zc });
  if (!framed) requestAnimationFrame(paint);
  framed = view;
}

/** Moves `view` to `place`, a move Previous pan or zoom can go back from (`run`: 'wheel', a drag's
 *  name, or none for a move of its own). A move to where the view already is is no move. */
function moveTo(view, place, run) {
  const now = placeNow();
  if (samePlace(now, place)) return;
  const tab = curView();
  const move = { tab, run, at: performance.now() };
  if (!goesOn(lastMove, move)) trails.set(tab, movedFrom(trails.get(tab) ?? [], now));
  lastMove = move;
  show(view, place);
}

/** ZP, ZC: the view goes back to where it was before its last move. */
function goBack(view) {
  const tab = curView();
  const back = trails.get(tab) ?? [];
  if (!back.length) {
    toast(esc('This view has not been panned or zoomed since it was opened: there is no earlier place to go back to.'));
    return;
  }
  trails.set(tab, back.slice(0, -1));
  lastMove = null;
  show(view, back.at(-1));
}

/** ZA: every open view zoomed to fit, the one shown and those in the other tabs, each a move of its own. */
function fitEveryView(view) {
  const tab = curView();
  for (const [other, place] of kept) {
    if (other === tab || !OPEN.includes(other) || samePlace(place, FIT)) continue;
    trails.set(other, movedFrom(trails.get(other) ?? [], place));
    kept.set(other, FIT);
  }
  moveTo(view, FIT);
}

/** ZO: zoomed out by two, about the middle of the view. */
function zoomOutByTwo(view) {
  const place = placeNow();
  moveTo(view, zoomAbout(place, view.fit(), middleOf(place, view.fit()), 1 / 2));
}

/** ZR: the next box dragged on the view, or the box between the next two corners clicked, is zoomed to. */
function beginRegion(view) {
  endRegion(true);
  region = { view, tab: curView(), from: null, pressed: false, id: null, box: null };
  view.host()?.classList.add('nav2d-region');
  refresh(); // the status bar says what to do (register.hints, below)
}

/** The box chosen for ZR is given up (Esc, another tab) or used; `quiet` while a refresh is under way. */
function endRegion(quiet) {
  if (!region) return;
  region.box?.remove();
  region.view.host()?.classList.remove('nav2d-region');
  region = null;
  if (!quiet) refresh();
}

/** The box chosen for ZR drawn on the screen, from its first corner to `to`. */
function drawRegion(to) {
  if (!region.box) {
    region.box = document.createElement('div');
    region.box.className = 'nav2d-box';
    document.body.append(region.box);
  }
  const [x0, y0] = region.from;
  const [x1, y1] = to;
  Object.assign(region.box.style, {
    left: `${Math.min(x0, x1)}px`,
    top: `${Math.min(y0, y1)}px`,
    width: `${Math.abs(x1 - x0)}px`,
    height: `${Math.abs(y1 - y0)}px`,
  });
}

/** ZR's box ends at the screen point `to`: the view is zoomed to it, as large as the drawing lets it.
 *  A box with no width or height is no box, and the next corner is waited for. */
function zoomToRegion(to) {
  const { view, from } = region;
  const a = inDrawing(view, ...from);
  const b = inDrawing(view, ...to);
  const drawing = view.svg()?.getBoundingClientRect();
  const place = a && b && drawing ? placeForBox(view.fit(), a, b, [drawing.width, drawing.height]) : null;
  if (!place) return;
  endRegion(true);
  moveTo(view, place);
  refresh();
}

/** Zooms the 2D view on screen to the box from `a` to `b`, in its drawing's units, as large as the
 *  drawing lets it (an error box's Show: the lines it is about). Nothing when no 2D view is shown. */
function showBox(a, b) {
  const view = shown();
  const drawing = view?.svg()?.getBoundingClientRect();
  const place = drawing ? placeForBox(view.fit(), a, b, [drawing.width, drawing.height]) : null;
  if (!place) return;
  moveTo(view, place);
  refresh();
}

/**
 * Before a 2D view is drawn: if its fit box is not the one its place was shown over (a section's
 * picture came, or an edit changed the drawing's size), its place, and each place it can go back to,
 * is moved onto the new box keeping the point at its middle and the magnification (refit).
 */
function keepPlaceOnNewFit() {
  const view = shown();
  if (!view) return;
  const tab = curView();
  const to = [...view.fit()];
  const from = fits.get(tab);
  fits.set(tab, to);
  if (!from || sameFit(from, to)) return;
  const rect = view.svg()?.getBoundingClientRect();
  const size = rect ? [rect.width, rect.height] : [];
  const place = refit(placeNow(), from, to, size);
  S.zoom = place.zoom;
  S.zc = place.zc;
  kept.set(tab, { zoom: place.zoom, zc: place.zc });
  if (trails.has(tab)) trails.set(tab, trails.get(tab).map((back) => refit(back, from, to, size)));
}

/** A tab is shown (each refresh, before it draws): the place it keeps, or fit for one never shown. */
function arrived() {
  const tab = curView();
  if (region && region.tab !== tab) endRegion(true);
  if (shown()) {
    const place = placeOnArrival(kept, tab);
    S.zoom = place.zoom;
    S.zc = place.zc;
    kept.set(tab, { zoom: place.zoom, zc: place.zc });
  }
}

/** The view under a host's event, with its drawing, or null when another view or none is shown. */
function viewOn(host) {
  const view = shown();
  if (!view || view.host() !== host || !view.svg()) return null;
  keepPlaceOnNewFit(); // a fit box changed since the last draw: move from what the view shows
  return view;
}

/** Whether a pointer event is on the view ZR is choosing a box in: on its host, while it is shown. */
const onRegionView = (event) => {
  const host = region?.view.host();
  return Boolean(host && event.target instanceof Node && host.contains(event.target) && viewOn(host) === region.view);
};

/** Whether ZR is choosing a box and this press is on its view: the press is ZR's, a corner of the box,
 *  and no tool's. core/plan.js asks this before it hands a press to the tool in use (register.tools,
 *  `press`), since both hear presses on the window first and the one listening first is the one that
 *  was added first. */
const regionHolds = (event) => Boolean(region && event.button === 0 && onRegionView(event));

/** ZR's presses, heard on the window before anything else on the page hears them: before the tools
 *  that listen on the document in its capture phase and stop the press there (a sketch tool's corner,
 *  a section mark picked), so they pick, place, open and move nothing. Only presses on the view ZR is
 *  choosing a box in count: a drag is the box; a click is a corner, and the next click the other. */
function watchForRegion() {
  window.addEventListener(
    'pointerdown',
    (event) => {
      if (!regionHolds(event)) {
        swallowClick = false;
        presses = pressedLast(presses, null);
        return;
      }
      event.preventDefault();
      event.stopImmediatePropagation();
      swallowClick = true;
      presses = pressedLast(presses, region.view.host());
      const at = [event.clientX, event.clientY];
      if (region.from) {
        zoomToRegion(at); // the second corner, clicked
        return;
      }
      Object.assign(region, { from: at, pressed: true, id: event.pointerId });
      drawRegion(at);
      try {
        region.view.host().setPointerCapture(event.pointerId);
      } catch {
        // A pointer the browser no longer has: the box is drawn while it stays over the view.
      }
    },
    true,
  );
  window.addEventListener(
    'pointermove',
    (event) => {
      if (!region?.from) return;
      drawRegion([event.clientX, event.clientY]);
      // Nothing else hears the pointer move while the box is chosen: no tool's preview follows it.
      if (region.pressed) event.stopImmediatePropagation();
    },
    true,
  );
  window.addEventListener(
    'pointerup',
    (event) => {
      if (!region?.pressed || event.pointerId !== region.id) return;
      event.stopImmediatePropagation();
      region.pressed = false;
      const at = [event.clientX, event.clientY];
      // Dragged: the box ends here. Clicked: that was the first corner, and the next click is the other.
      if (Math.hypot(at[0] - region.from[0], at[1] - region.from[1]) >= CLICK_PX) zoomToRegion(at);
    },
    true,
  );
  // The mouse's own events of a press ZR took are not the view's either.
  for (const kind of ['mousedown', 'mouseup', 'click']) {
    window.addEventListener(
      kind,
      (event) => {
        if (!swallowClick || event.button !== 0) return;
        if (kind === 'click') swallowClick = false;
        event.preventDefault();
        event.stopImmediatePropagation();
      },
      true,
    );
  }
  // Nor is a double click made of a press ZR took (two corners clicked close together, or the last
  // corner and a click straight after it): it would open a section mark. Its target is on the view, or
  // out of the page when ZR's zoom drew the view again under it.
  window.addEventListener(
    'dblclick',
    (event) => {
      const host = regionDouble(presses);
      if (!host || !(event.target instanceof Node) || (event.target.isConnected && !host.contains(event.target))) return;
      presses = [];
      event.preventDefault();
      event.stopImmediatePropagation();
    },
    true,
  );
}

/** The wheel, a touchpad, the middle button and a pinch, heard on a view's host, which is never replaced. */
function watch(host) {
  bound.add(host);
  host.addEventListener(
    'wheel',
    (event) => {
      const view = viewOn(host);
      if (!view) return;
      // Not the page's scroll, nor (with Ctrl, as a pinch comes) the browser's own zoom.
      event.preventDefault();
      const asked = wheelIntent(event);
      const at = inDrawing(view, event.clientX, event.clientY);
      if (!asked || !at) return;
      if (asked.zoom) {
        if (asked.zoom !== 1) moveTo(view, zoomAbout(placeNow(), view.fit(), at, asked.zoom), 'wheel');
        return;
      }
      // A touchpad's scroll: the drawing moves by what lies between the two points on screen.
      const to = inDrawing(view, event.clientX + asked.pan[0], event.clientY + asked.pan[1]);
      if (to) moveTo(view, panBy(placeNow(), view.fit(), to[0] - at[0], to[1] - at[1]), 'wheel');
    },
    { passive: false },
  );
  // A pinch in a browser that sends it as gesture events, not as a wheel with Ctrl: the scale the
  // fingers give, about the point between them; never the browser's own zoom of the page.
  let pinched = null;
  host.addEventListener('gesturestart', (event) => {
    if (!viewOn(host)) return;
    event.preventDefault();
    pinched = Number.isFinite(event.scale) && event.scale > 0 ? event.scale : 1;
  });
  host.addEventListener('gesturechange', (event) => {
    const view = viewOn(host);
    if (!view || pinched === null) return;
    event.preventDefault();
    const factor = gestureFactor(pinched, event.scale);
    pinched = factor === 1 ? pinched : event.scale;
    const at = inDrawing(view, event.clientX, event.clientY);
    if (at && factor !== 1) moveTo(view, zoomAbout(placeNow(), view.fit(), at, factor), 'wheel');
  });
  host.addEventListener('gestureend', (event) => {
    if (pinched === null) return;
    event.preventDefault();
    pinched = null;
  });
  // A middle press is navigation, never the browser's own scrolling by the middle button, nor a paste.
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
    if (event.shiftKey) {
      // Shift and the middle button turn a 3D view; in a 2D view they do nothing.
      lastClick = null;
      return;
    }
    const at = [event.clientX, event.clientY];
    drags += 1;
    const zooms = event.ctrlKey;
    pan = { view, id: event.pointerId, run: `drag ${drags}`, zooms, from: at, last: at, far: 0 };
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
    const { view } = pan;
    if (pan.zooms) {
      // Ctrl held: down nearer, up farther, about the middle of the view, which stays where it was.
      const place = placeNow();
      moveTo(view, zoomAbout(place, view.fit(), middleOf(place, view.fit()), dragFactor(event.clientY - pan.last[1])), pan.run);
    } else {
      // Both points through the drawing as it is now: the drawing moves by what lay between them.
      const from = inDrawing(view, ...pan.last);
      const to = inDrawing(view, event.clientX, event.clientY);
      if (from && to) moveTo(view, panBy(placeNow(), view.fit(), to[0] - from[0], to[1] - from[1]), pan.run);
    }
    pan.last = [event.clientX, event.clientY];
    pan.far = Math.max(pan.far, Math.hypot(event.clientX - pan.from[0], event.clientY - pan.from[1]));
  });
  const end = (event, cancelled) => {
    if (!pan || event.pointerId !== pan.id) return;
    const { view, far, zooms } = pan;
    pan = null;
    if (cancelled || zooms || far >= CLICK_PX) {
      lastClick = null;
      return;
    }
    const click = { at: performance.now(), x: event.clientX, y: event.clientY };
    if (doubled(lastClick, click)) {
      lastClick = null;
      moveTo(view, FIT);
    } else lastClick = click;
  };
  host.addEventListener('pointerup', (event) => end(event, false));
  host.addEventListener('pointercancel', (event) => end(event, true));
}

/**
 * Joins navigation to the page, once, when the frame is taken over: every refresh first shows the
 * shown tab's own place and then listens on the shown view's host; the zoom buttons zoom about the
 * view's middle (Zoom to fit shows the fit box); the view bar says the zoom as it now is; and Esc gives
 * up a box being chosen for ZR, and does nothing else then.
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
    keepPlaceOnNewFit();
    const place = placeNow();
    const by = button.dataset.a === 'in' ? STEP : 1 / STEP;
    moveTo(view, button.dataset.a === 'fit' ? FIT : zoomAbout(place, view.fit(), middleOf(place, view.fit()), by));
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
  watchForRegion();
  // A pinch anywhere on the page (over the palette, the ribbon, the browser) zooms nothing of the
  // browser's: the page is the program's window, and only a view zooms. A view's host has zoomed it
  // already. The browser's own zoom stays on Ctrl and + or -.
  window.addEventListener(
    'wheel',
    (event) => {
      if (event.ctrlKey) event.preventDefault();
    },
    { passive: false },
  );
  for (const kind of ['gesturestart', 'gesturechange', 'gestureend']) window.addEventListener(kind, (event) => event.preventDefault());
  window.addEventListener(
    'keydown',
    (event) => {
      if (event.key !== 'Escape' || !region) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      endRegion(false);
    },
    true,
  );
}

// Before the plan pane draws, a view whose fit box changed keeps what it showed (keepPlaceOnNewFit).
register.layers({ id: 'nav2d-new-fit', order: -100, before: keepPlaceOnNewFit });

// While a box is being chosen for ZR, the status bar says how, before any tool's words.
register.hints({ id: 'zoom-in-region', order: 0, hint: () => (region ? REGION_WORDS : undefined) });

// The zoom shortcuts (core/shortcuts.js), each on the 2D view shown.
const in2d = () => Boolean(shown());
const onShown = (command) => () => {
  const view = shown();
  if (!view) return;
  keepPlaceOnNewFit();
  command(view);
};
for (const shortcut of [
  { id: 'zoom-to-fit', label: 'Zoom to fit', keys: ['ZF', 'ZE', 'ZX'], run: onShown((view) => moveTo(view, FIT)) },
  { id: 'zoom-all-to-fit', label: 'Zoom all to fit', keys: ['ZA'], run: onShown(fitEveryView) },
  { id: 'zoom-in-region', label: 'Zoom in region', keys: ['ZR', 'ZZ'], run: onShown(beginRegion) },
  { id: 'zoom-out-by-two', label: 'Zoom out by two', keys: ['ZO', 'ZV'], run: onShown(zoomOutByTwo) },
  { id: 'previous-pan-zoom', label: 'Previous pan or zoom', keys: ['ZP', 'ZC'], run: onShown(goBack) },
]) {
  register.shortcuts({ ...shortcut, when: in2d });
}

// The zoom rows of the right-click menu (core/menu.js), in the other program's words and order
// (construct-standard 01-the-page.md 9.3, read 6 Dec), on the 2D view shown. Its Next Pan/Zoom has
// no counterpart here yet.
register.menus({
  id: 'nav2d-zoom',
  order: 800,
  items: () =>
    in2d()
      ? [
          { label: 'Zoom In Region', run: onShown(beginRegion) },
          { label: 'Zoom Out (2x)', run: onShown(zoomOutByTwo) },
          { label: 'Zoom To Fit', run: onShown((view) => moveTo(view, FIT)) },
          { label: 'Previous Pan/Zoom', run: onShown(goBack) },
        ]
      : undefined,
});

export {
  DRAG_PER_100_PX, FARTHEST, FIT, MOST_BACK, MOST_STEPS, NEAREST, NOTCH, REGION_WORDS, STEP, WHEEL_RUN_MS, doubled, dragFactor, gestureFactor, goesOn, middleOf,
  movedFrom, panBy, placeForBox, placeOnArrival, pointIn, pressedLast, refit, regionDouble, regionHolds, samePlace, showBox, takeOverNavigation, wheelIntent, zoomAbout,
  zoomWords,
};
