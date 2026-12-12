// Navigation in the 2D views (app/core/nav2d.js, plan job 11.1b): zooming about a point keeps that
// point where it is on screen, a pan moves the drawing by the amount dragged, a wheel's notch is one
// press of the zoom buttons, a pinch follows the fingers, a Ctrl and middle-button drag zooms a step
// for every 100 pixels, the box chosen for ZR is shown whole and as near as it can be, Previous pan or
// zoom counts a drag and a run of the wheel as one move each, and a view tab gone back to shows the
// place it was left at. No browser needed: where a point of the drawing is on screen is worked out here
// as SVG draws a viewBox with preserveAspectRatio "xMidYMid meet", apart from the module. The page's
// own wheel, middle drags, double middle click, pinch and shortcuts are checked in the two-browser
// test's section "Wheel zoom, middle-button pan and zoom to fit, in a plan and a section".
//
//   node check_nav2d.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const nav = await import(pathToFileURL(resolve(here, '../../../app/core/nav2d.js')).href);
const {
  DRAG_PER_100_PX, FARTHEST, FIT, MOST_BACK, MOST_STEPS, NEAREST, NOTCH, STEP, WHEEL_RUN_MS, doubled, dragFactor, gestureFactor, goesOn, middleOf, movedFrom, panBy,
  placeForBox, placeOnArrival, pointIn, pressedLast, refit, regionDouble, samePlace, wheelIntent, zoomAbout, zoomWords,
} = nav;

let passed = 0;
const check = (label, ok, detail = '') => {
  assert.ok(ok, `${label}${detail ? ` (${detail})` : ''}`);
  passed += 1;
};
const near = (a, b, within = 1e-6) => Math.abs(a - b) <= within * Math.max(1, Math.abs(a), Math.abs(b));
const tidyZoom = (zoom) => Number(zoom.toPrecision(12));
const nearPoint = (a, b, within) => near(a[0], b[0], within) && near(a[1], b[1], within);

// The demo's viewBox of a place over a fit box (demo/index.html, viewBox()), before its rounding.
const viewBoxOf = (place, fit) => {
  const [cx, cy] = place.zc ?? [fit[0] + fit[2] / 2, fit[1] + fit[3] / 2];
  const [w, h] = [fit[2] / place.zoom, fit[3] / place.zoom];
  return [cx - w / 2, cy - h / 2, w, h];
};
// "xMidYMid meet" in a drawing W by H pixels: one scale for both axes, the viewBox centred.
const drawn = (box, W, H) => {
  const k = Math.min(W / box[2], H / box[3]);
  return { k, ox: (W - box[2] * k) / 2 - box[0] * k, oy: (H - box[3] * k) / 2 - box[1] * k };
};
const toScreen = ([x, y], box, W, H) => {
  const { k, ox, oy } = drawn(box, W, H);
  return [x * k + ox, y * k + oy];
};
const fromScreen = ([sx, sy], box, W, H) => {
  const { k, ox, oy } = drawn(box, W, H);
  return [(sx - ox) / k, (sy - oy) / k];
};

// The plan's fit box (core/frame.js, VB.l1), a section's as core sectionview.js makes one, and a tall one.
const fits = [
  [-2500, -2500, 17000, 13000],
  [-2480, -6720, 12960, 8960],
  [0, 0, 4000, 30000],
];
// A wide drawing, a tall one and a square one, in pixels.
const panes = [
  [1015, 640],
  [400, 900],
  [700, 700],
];

// --- The point under the cursor, worked out from the place shown, before the frame draws it ---
for (const fit of fits) {
  for (const [W, H] of panes) {
    const box = viewBoxOf({ zoom: 2.5, zc: [fit[0] + fit[2] * 0.3, fit[1] + fit[3] * 0.6] }, fit);
    for (const cursor of [[W * 0.1, H * 0.2], [W / 2, H / 2], [W - 1, H - 1]]) {
      const at = pointIn(box, [40, 70, W, H], cursor[0] + 40, cursor[1] + 70);
      check(`the point under ${cursor.map(Math.round)} in a ${W} by ${H} drawing is the one SVG draws there`, nearPoint(at, fromScreen(cursor, box, W, H), 1e-12), `${at}`);
    }
  }
}
check('a drawing with no size has no point under the cursor', pointIn([0, 0, 10, 10], [0, 0, 0, 100], 5, 5) === null && pointIn([0, 0, 0, 10], [0, 0, 100, 100], 5, 5) === null, '');
check('nor a viewBox that is not one', pointIn([0, 0, 10], [0, 0, 100, 100], 5, 5) === null && pointIn([0, NaN, 10, 10], [0, 0, 100, 100], 5, 5) === null, '');

// --- A view whose fit box changes shows what it showed: the same point, the same magnification ---
// A section's picture comes after an early turn of the wheel, or an edit makes the drawing bigger: the
// fit box changes, and every point of the view stays where it was on screen.
for (const from of fits) {
  const grown = [from[0] - 3000, from[1] - 1000, from[2] * 1.6, from[3] * 1.25];
  const moved = [from[0] + 750, from[1] - 420, from[2], from[3]];
  const shrunk = [from[0] + 100, from[1] + 200, from[2] * 0.5, from[3] * 0.7];
  for (const to of [grown, moved, shrunk]) {
    for (const [W, H] of panes) {
      const middle = [from[0] + from[2] / 2, from[1] + from[3] / 2];
      for (const start of [{ zoom: 1.4, zc: null }, { zoom: 3.2, zc: [middle[0] + from[2] * 0.21, middle[1] - from[3] * 0.13] }, { zoom: 0.6, zc: [middle[0] - 900, middle[1] + 450] }]) {
        const after = refit(start, from, to, [W, H]);
        const was = viewBoxOf(start, from);
        const now = viewBoxOf(after, to);
        for (const point of [middle, [from[0], from[1]], [from[0] + from[2] * 0.8, from[1] + from[3] * 0.3]]) {
          check(
            `a ${W} by ${H} view at ${start.zoom} whose fit box goes from ${from} to ${to} keeps ${point.map(Math.round)} where it was on screen`,
            nearPoint(toScreen(point, now, W, H), toScreen(point, was, W, H), 1e-9),
            `${toScreen(point, now, W, H)} against ${toScreen(point, was, W, H)}`,
          );
        }
      }
    }
  }
  check('a view zoomed to fit stays zoomed to fit, to its new box', samePlace(refit(FIT, from, grown, [800, 600]), FIT), JSON.stringify(refit(FIT, from, grown, [800, 600])));
  const placeShown = { zoom: 2, zc: [from[0] + 10, from[1] + 20] };
  const noSize = refit(placeShown, from, grown);
  check(
    'with no drawing on screen, a view takes the new box as its shape: its middle stays and it is as near in units',
    near(noSize.zc[0], from[0] + 10) && near(noSize.zc[1], from[1] + 20) && near(noSize.zoom, tidyZoom((2 * Math.min(grown[2] / from[2], grown[3] / from[3])))),
    JSON.stringify(noSize),
  );
}
check('a magnification past the nearest is held at the nearest', refit({ zoom: 90, zc: [0, 0] }, [0, 0, 1000, 1000], [0, 0, 4000, 4000], [500, 500]).zoom === NEAREST, '');

// --- Zooming about a point keeps it under the cursor ---
for (const fit of fits) {
  for (const [W, H] of panes) {
    // From fit, from a place zoomed in and panned, and from one zoomed out past the fit.
    const middle = [fit[0] + fit[2] / 2, fit[1] + fit[3] / 2];
    const starts = [FIT, { zoom: 3.2, zc: [middle[0] + fit[2] * 0.21, middle[1] - fit[3] * 0.13] }, { zoom: 0.6, zc: [middle[0] - 900, middle[1] + 450] }];
    for (const start of starts) {
      for (const factor of [STEP, 1 / STEP, 1.05, 3, 0.37]) {
        for (const cursor of [[W * 0.2, H * 0.3], [W * 0.85, H * 0.9], [W / 2, H / 2], [3, H - 2]]) {
          const box = viewBoxOf(start, fit);
          const under = fromScreen(cursor, box, W, H);
          const after = zoomAbout(start, fit, under, factor);
          const now = viewBoxOf(after, fit);
          check(
            `zooming by ${factor.toFixed(3)} about the cursor at ${cursor.map(Math.round)} in a ${W} by ${H} drawing leaves the same point under it`,
            nearPoint(fromScreen(cursor, now, W, H), under, 1e-9) && nearPoint(toScreen(under, now, W, H), cursor, 1e-9),
            `${fromScreen(cursor, now, W, H)} against ${under}`,
          );
          const asked = Math.min(NEAREST, Math.max(FARTHEST, start.zoom * factor));
          check('and zooms by the factor asked, within the limits', near(after.zoom, asked, 1e-11), `${after.zoom} against ${asked}`);
        }
      }
    }
  }
}

// --- The buttons: about the middle of the view, a step at a time, back to fit exactly ---
{
  const fit = fits[0];
  const inOnce = zoomAbout(FIT, fit, middleOf(FIT, fit), STEP);
  check('Zoom in from fit is one step nearer about the middle, with no middle of its own', inOnce.zoom === STEP && inOnce.zc === null, JSON.stringify(inOnce));
  check('and Zoom out takes it back to zoomed to fit', zoomAbout(inOnce, fit, middleOf(inOnce, fit), 1 / STEP).zoom === 1, '');
  let place = FIT;
  for (let i = 0; i < 7; i += 1) place = zoomAbout(place, fit, middleOf(place, fit), STEP);
  check('seven steps in are 1.4 to the seventh', near(place.zoom, STEP ** 7, 1e-11) && place.zc === null, JSON.stringify(place));
  for (let i = 0; i < 7; i += 1) place = zoomAbout(place, fit, middleOf(place, fit), 1 / STEP);
  check('and seven steps out come back to exactly 1, zoomed to fit', place.zoom === 1 && place.zc === null && zoomWords(place) === 'Zoomed to fit', JSON.stringify(place));
  // The buttons after the wheel: they zoom about the middle the wheel left, so the middle stays.
  const wheeled = zoomAbout(FIT, fit, [1000, 900], STEP);
  const pressed = zoomAbout(wheeled, fit, middleOf(wheeled, fit), STEP);
  check(
    'after a notch of the wheel, Zoom in zooms on from where the wheel left the view, about its middle',
    near(pressed.zoom, STEP * STEP, 1e-11) && nearPoint(pressed.zc, wheeled.zc, 1e-12),
    JSON.stringify([wheeled, pressed]),
  );
  check('the middle of a place with none of its own is its fit box\'s', nearPoint(middleOf(FIT, fit), [6000, 4000], 0), '');
}

// --- The limits: no nearer than NEAREST, no farther than FARTHEST; the point still stays ---
{
  const fit = fits[0];
  const [W, H] = panes[0];
  const cursor = [W * 0.7, H * 0.25];
  for (const [label, start, factor, end] of [
    ['nearest', { zoom: NEAREST / 2, zc: [4000, 3000] }, 3, NEAREST],
    ['farthest', { zoom: FARTHEST * 2, zc: [4000, 3000] }, 1 / 3, FARTHEST],
  ]) {
    const under = fromScreen(cursor, viewBoxOf(start, fit), W, H);
    const after = zoomAbout(start, fit, under, factor);
    check(`a zoom past the ${label} stops at it`, after.zoom === end, JSON.stringify(after));
    check(`and the point under the cursor stays there at the ${label}`, nearPoint(fromScreen(cursor, viewBoxOf(after, fit), W, H), under, 1e-9), '');
    check(`at the ${label}, a zoom further on leaves the place as it was`, zoomAbout(after, fit, under, factor) === after, '');
  }
  check('a factor that is no number leaves the place as it was', zoomAbout(FIT, fit, [0, 0], Number.NaN) === FIT, '');
}

// --- A pan moves the drawing by the amount dragged ---
for (const fit of fits) {
  for (const [W, H] of panes) {
    for (const start of [FIT, { zoom: 2.7, zc: [fit[0] + fit[2] * 0.3, fit[1] + fit[3] * 0.6] }, { zoom: 0.4, zc: null }]) {
      const box = viewBoxOf(start, fit);
      const from = [W * 0.3, H * 0.6];
      const to = [W * 0.3 + 137, H * 0.6 - 61];
      const grabbed = fromScreen(from, box, W, H);
      // The page reads both points through the drawing as it is, and moves it by what lay between.
      const [ax, ay] = grabbed;
      const [bx, by] = fromScreen(to, box, W, H);
      const after = panBy(start, fit, bx - ax, by - ay);
      const now = viewBoxOf(after, fit);
      check(
        `a drag of 137 by -61 pixels in a ${W} by ${H} drawing at zoom ${start.zoom} brings the point grabbed to where the drag ends`,
        nearPoint(toScreen(grabbed, now, W, H), to, 1e-9),
        `${toScreen(grabbed, now, W, H)} against ${to}`,
      );
      check('and keeps the zoom', after.zoom === start.zoom, '');
      const back = panBy(after, fit, ax - bx, ay - by);
      check('a drag back by the same amount returns to the place it began at', back.zoom === start.zoom && nearPoint(middleOf(back, fit), middleOf(start, fit), 1e-12), JSON.stringify(back));
    }
  }
}

// --- The wheel, a touchpad and a pinch ---
const zoomOf = (event) => wheelIntent(event)?.zoom;
const mouse = (deltaY, wheelDeltaY, more = {}) => ({ deltaX: 0, deltaY, deltaMode: 0, ctrlKey: false, wheelDeltaY, ...more });
check('a mouse wheel notch towards the screen (deltaY -100, wheelDeltaY 120) is one notch (1.15) nearer', near(zoomOf(mouse(-100, 120)), NOTCH, 1e-12), '');
check('one away is one notch farther', near(zoomOf(mouse(100, -120)), 1 / NOTCH, 1e-12), '');
check('a notch is 1.15, as the real program zooms, not a press of Zoom in', NOTCH === 1.15 && NOTCH !== STEP && near(zoomOf(mouse(-100, 120)), 1.15, 1e-12), String(zoomOf(mouse(-100, 120))));
check('a notch in and a notch out put the view back exactly', zoomOf(mouse(-100, 120)) * zoomOf(mouse(100, -120)) === 1, '');
check(
  "a notch is a notch at any page zoom: the page at twice its size (deltaY -50) or half (-200) is one notch",
  near(zoomOf(mouse(-50, 120)), NOTCH, 1e-12) && near(zoomOf(mouse(-200, 120)), NOTCH, 1e-12),
  '',
);
check('a notch of a wheel scrolling more lines a notch (deltaY -133) is still one notch', near(zoomOf(mouse(-133.3, 120)), NOTCH, 1e-12), '');
check('two notches in one event (wheelDeltaY 240) are two notches', near(zoomOf(mouse(-200, 240)), NOTCH ** 2, 1e-12), '');
check('a wheel spun hard moves at most three notches in one event', near(zoomOf(mouse(-1000, 1200)), NOTCH ** MOST_STEPS, 1e-12), '');
check('a notch given in lines (deltaY -3, deltaMode 1) is one notch', near(zoomOf({ deltaY: -3, deltaMode: 1 }), NOTCH, 1e-12), '');
check('one line (a wheel set to scroll one line a notch) is one notch too', near(zoomOf({ deltaY: 1, deltaMode: 1 }), 1 / NOTCH, 1e-12), '');
check('a page (deltaMode 2) is three notches', near(zoomOf({ deltaY: -1, deltaMode: 2 }), NOTCH ** 3, 1e-12), '');
check('in a browser with no wheelDeltaY, a 100 pixel step with nothing sideways is a notch', near(zoomOf(mouse(-100, undefined)), NOTCH, 1e-12), '');
// A touchpad: wheelDeltaY three times the pixels the other way, or sideways movement, or small steps.
const pad = (deltaX, deltaY) => ({ deltaX, deltaY, deltaMode: 0, ctrlKey: false, wheelDeltaY: -3 * deltaY });
check('a touchpad scroll (deltaY 4, wheelDeltaY -12) pans the drawing up 4 pixels', JSON.stringify(wheelIntent(pad(0, 4))) === JSON.stringify({ pan: [-0, -4] }), JSON.stringify(wheelIntent(pad(0, 4))));
check('a touchpad scroll of 40 (wheelDeltaY -120, a multiple of 120 but three times the pixels) pans', JSON.stringify(wheelIntent(pad(0, 40))) === JSON.stringify({ pan: [-0, -40] }), JSON.stringify(wheelIntent(pad(0, 40))));
check('a sideways touchpad scroll pans sideways', JSON.stringify(wheelIntent(pad(-6, 0))) === JSON.stringify({ pan: [6, -0] }), JSON.stringify(wheelIntent(pad(-6, 0))));
check(
  'in a browser with no wheelDeltaY, small steps and anything sideways pan',
  Boolean(wheelIntent(mouse(3, undefined)).pan) && Boolean(wheelIntent({ deltaX: 2, deltaY: 80, deltaMode: 0 }).pan),
  '',
);
// One swipe of the fingers, a hundred small steps: it pans by their sum and zooms not at all.
{
  let zoom = 1;
  const moved = [0, 0];
  for (let i = 0; i < 100; i += 1) {
    const asked = wheelIntent(pad(0.5, 2 + (i % 3) * 0.25));
    if (asked.zoom) zoom *= asked.zoom;
    else {
      moved[0] += asked.pan[0];
      moved[1] += asked.pan[1];
    }
  }
  check('a swipe of a hundred small steps zooms not at all and pans by their sum', zoom === 1 && near(moved[0], -50) && near(moved[1], -224.75), `${zoom} ${moved}`);
}
check('a pinch (Ctrl, deltaY -5) scales by e^0.05, following the fingers', near(zoomOf({ deltaY: -5, deltaMode: 0, ctrlKey: true }), Math.exp(0.05), 1e-12), '');
check('a fast pinch (Ctrl, deltaY -60) zooms at most a notch an event, whatever wheelDeltaY says', near(zoomOf({ deltaY: -60, deltaMode: 0, ctrlKey: true, wheelDeltaY: 72 }), NOTCH, 1e-12) && near(zoomOf({ deltaY: -20, deltaMode: 0, ctrlKey: true, wheelDeltaY: 120 }), NOTCH, 1e-12) && near(zoomOf({ deltaY: -10, deltaMode: 0, ctrlKey: true, wheelDeltaY: 120 }), Math.exp(0.1), 1e-12), '');
check('a pinch apart and together undo each other', near(zoomOf({ deltaY: -7.5, deltaMode: 0, ctrlKey: true }) * zoomOf({ deltaY: 7.5, deltaMode: 0, ctrlKey: true }), 1, 1e-12), '');
check(
  'a mouse wheel notch with Ctrl held is one notch, not a leap',
  near(zoomOf({ deltaY: -100, deltaMode: 0, ctrlKey: true, wheelDeltaY: 120 }), NOTCH, 1e-12) && near(zoomOf({ deltaY: 3, deltaMode: 1, ctrlKey: true }), 1 / NOTCH, 1e-12),
  '',
);
{
  let zoom = 1;
  for (let i = 0; i < 100; i += 1) zoom *= zoomOf({ deltaY: -1, deltaMode: 0, ctrlKey: true });
  check('a pinch of a hundred small steps follows the fingers: e^1 in all, not a hundred steps', near(zoom, Math.E, 1e-9), String(zoom));
}
check('an event with no delta asks nothing', wheelIntent({ deltaY: 0, deltaX: 0, deltaMode: 0 }) === null && wheelIntent({ deltaMode: 0 }) === null, '');
check('nor one with Ctrl and no delta', wheelIntent({ deltaY: 0, deltaMode: 0, ctrlKey: true }) === null, '');
check('nor one in an unknown mode', wheelIntent({ deltaY: 5, deltaMode: 7 }) === null, '');
// A pinch as gesture events: each event's scale over the last's.
check('a gesture from scale 1 to 1.2 zooms by 1.2', near(gestureFactor(1, 1.2), 1.2, 1e-12), '');
check('from 1.2 to 0.9 by 0.75', near(gestureFactor(1.2, 0.9), 0.75, 1e-12), '');
check('a scale that is not one zooms not at all', gestureFactor(1, 0) === 1 && gestureFactor(1, NaN) === 1 && gestureFactor(0, 1.2) === 1, '');

// --- The view bar's words ---
check('zoomed to fit says so', zoomWords(FIT) === 'Zoomed to fit', zoomWords(FIT));
check('zoom 1 moved off the middle is 100%', zoomWords({ zoom: 1, zc: [10, 20] }) === '100%', '');
check('a step in is 140%', zoomWords({ zoom: STEP, zc: null }) === '140%', '');
check('the farthest is 25%', zoomWords({ zoom: FARTHEST, zc: null }) === '25%', '');

// --- Each view tab keeps its own place ---
{
  const kept = new Map([['plan:l1', { zoom: 2.2, zc: [100, 200] }]]);
  check('on a tab gone back to, the place it was left at', placeOnArrival(kept, 'plan:l1') === kept.get('plan:l1'), '');
  check(
    'on the tab already shown, opened again (the demo zoomed to fit), still the place it was left at',
    JSON.stringify(placeOnArrival(kept, 'plan:l1')) === JSON.stringify({ zoom: 2.2, zc: [100, 200] }),
    JSON.stringify(placeOnArrival(kept, 'plan:l1')),
  );
  check('on a tab opened anew, zoomed to fit', placeOnArrival(kept, 'plan:l2') === FIT, '');
}

// --- A double click of the middle button ---
check('two clicks 300 ms and 3 pixels apart are a double click', doubled({ at: 1000, x: 50, y: 50 }, { at: 1300, x: 52, y: 52 }), '');
check('two clicks 600 ms apart are not', !doubled({ at: 1000, x: 50, y: 50 }, { at: 1600, x: 50, y: 50 }), '');
check('two clicks 10 pixels apart are not', !doubled({ at: 1000, x: 50, y: 50 }, { at: 1100, x: 60, y: 50 }), '');
check('a first click is not a double click', !doubled(null, { at: 1000, x: 50, y: 50 }), '');

// A double click made of a press ZR took is ZR's, however long that press was held: the last two
// presses are kept, each the host ZR took it on or null.
const zrHost = { name: 'plan' };
check('the last two presses are kept, oldest first', JSON.stringify(pressedLast([null, zrHost], null)) === JSON.stringify([zrHost, null]), '');
check('a first press is kept alone', pressedLast([], zrHost).length === 1 && pressedLast([], zrHost)[0] === zrHost, '');
check("two corners ZR took make a double click that is ZR's", regionDouble(pressedLast(pressedLast([], zrHost), zrHost)) === zrHost, '');
check("ZR's last corner and a click after it make a double click that is ZR's", regionDouble(pressedLast([zrHost], null)) === zrHost, '');
check("a click and then ZR's corner make a double click that is ZR's", regionDouble(pressedLast([null], zrHost)) === zrHost, '');
check("two presses ZR did not take make a double click that is not ZR's", regionDouble(pressedLast(pressedLast([zrHost], null), null)) === null, '');
check("no presses, no double click of ZR's", regionDouble([]) === null, '');

// --- A drag with Ctrl and the middle button: about the middle of the view, down nearer, 1.2725 a 100 pixels ---
check('100 pixels down is 1.2725 nearer, as the real program zooms', DRAG_PER_100_PX === 1.2725 && near(dragFactor(100), 1.2725, 1e-12), String(dragFactor(100)));
check('100 pixels up is as much farther', near(dragFactor(-100), 1 / 1.2725, 1e-12), String(dragFactor(-100)));
check('200 pixels down is about 1.62, 1.2725 squared (an exponential scale)', near(dragFactor(200), 1.2725 ** 2, 1e-12) && Math.abs(dragFactor(200) - 1.62) < 0.005, String(dragFactor(200)));
check('no move up or down zooms not at all', dragFactor(0) === 1, '');
check('a move that is no number zooms not at all', dragFactor(Number.NaN) === 1, '');
{
  let factor = 1;
  for (let i = 0; i < 10; i += 1) factor *= dragFactor(10);
  check('a drag of 100 pixels down in ten moves zooms as far as in one', near(factor, 1.2725, 1e-12), String(factor));
  const fit = fits[0];
  const start = { zoom: 1.3, zc: [7000, 2000] };
  const middle = middleOf(start, fit);
  let place = start;
  for (const dy of [12, 30, -7, 55, -21, 40]) place = zoomAbout(place, fit, middleOf(place, fit), dragFactor(dy));
  check(
    'and the middle of the view stays where it was throughout',
    nearPoint(middleOf(place, fit), middle, 1e-9) && near(place.zoom, 1.3 * 1.2725 ** 1.09, 1e-9),
    JSON.stringify(place),
  );
  for (const dy of [-40, 21, -55, 7, -30, -12]) place = zoomAbout(place, fit, middleOf(place, fit), dragFactor(dy));
  check('the same drag back puts the view back', near(place.zoom, 1.3, 1e-9) && nearPoint(middleOf(place, fit), middle, 1e-9), JSON.stringify(place));
}

// --- ZR: the box chosen is shown whole, at the middle of the view, as near as it can be ---
for (const fit of fits) {
  for (const [W, H] of panes) {
    for (const start of [FIT, { zoom: 2.7, zc: [fit[0] + fit[2] * 0.3, fit[1] + fit[3] * 0.6] }, { zoom: 0.4, zc: null }]) {
      const box = viewBoxOf(start, fit);
      for (const [p, q] of [
        [[W * 0.2, H * 0.3], [W * 0.45, H * 0.5]],
        [[W * 0.9, H * 0.1], [W * 0.6, H * 0.7]],
        [[10, 10], [W - 10, 14]],
      ]) {
        const a = fromScreen(p, box, W, H);
        const b = fromScreen(q, box, W, H);
        const after = placeForBox(fit, a, b, [W, H]);
        const now = viewBoxOf(after, fit);
        const [sa, sb] = [toScreen(a, now, W, H), toScreen(b, now, W, H)];
        const inside = ([x, y]) => x >= -1e-6 && x <= W + 1e-6 && y >= -1e-6 && y <= H + 1e-6;
        const label = `the box from ${p.map(Math.round)} to ${q.map(Math.round)} in a ${W} by ${H} drawing at zoom ${start.zoom}`;
        check(`${label} is shown at the middle of the drawing`, nearPoint([(sa[0] + sb[0]) / 2, (sa[1] + sb[1]) / 2], [W / 2, H / 2], 1e-9), `${sa} ${sb}`);
        // On screen the box is (q - p) pixels at the zoom it was chosen at: the zoom that makes it reach
        // across the drawing one way and stay whole the other is that zoom times the lesser of W and H over it.
        const wanted = start.zoom * Math.min(W / Math.abs(q[0] - p[0]), H / Math.abs(q[1] - p[1]));
        if (wanted < FARTHEST || wanted > NEAREST) {
          check('a box past the limits is shown at the limit it is past', after.zoom === (wanted < FARTHEST ? FARTHEST : NEAREST), `${JSON.stringify(after)} for ${wanted}`);
        } else {
          check('whole in the drawing', inside(sa) && inside(sb), `${sa} ${sb}`);
          const fills = near(Math.abs(sb[0] - sa[0]), W, 1e-9) || near(Math.abs(sb[1] - sa[1]), H, 1e-9);
          check('and as large as the drawing lets it: it reaches across the drawing one way', fills && near(after.zoom, wanted, 1e-9), `${sa} ${sb} ${after.zoom} for ${wanted}`);
        }
      }
    }
  }
}
{
  const fit = fits[0];
  const size = panes[0];
  check('a box with no width is no box', placeForBox(fit, [100, 100], [100, 900], size) === null, '');
  check('nor one with no height', placeForBox(fit, [100, 100], [900, 100], size) === null, '');
  check('nor one whose corner is no number', placeForBox(fit, [100, 100], [Number.NaN, 900], size) === null, '');
  check('nor a box in a drawing with no size', placeForBox(fit, [100, 100], [900, 900], [0, 640]) === null, '');
  const tiny = placeForBox(fit, [1000, 1000], [1001, 1001], size);
  check('a box smaller than the nearest zoom shows is shown at the nearest, about its middle', tiny.zoom === NEAREST && nearPoint(tiny.zc, [1000.5, 1000.5], 0), JSON.stringify(tiny));
  const huge = placeForBox(fit, [-1e6, -1e6], [1e6, 1e6], size);
  check('one larger than the farthest shows is shown at the farthest', huge.zoom === FARTHEST, JSON.stringify(huge));
  for (const [W, H] of panes) {
    const whole = placeForBox(fit, [fit[0], fit[1]], [fit[0] + fit[2], fit[1] + fit[3]], [W, H]);
    check(`the fit box itself, in a ${W} by ${H} drawing, is zoomed to fit`, whole.zoom === 1 && whole.zc === null, JSON.stringify(whole));
  }
}

// --- Previous pan or zoom: what is one move ---
check('a place is the same place as itself written again', samePlace(FIT, { zoom: 1, zc: null }) && samePlace({ zoom: 2, zc: [1, 2] }, { zoom: 2, zc: [1, 2] }), '');
check('a place with another middle is not', !samePlace({ zoom: 2, zc: [1, 2] }, { zoom: 2, zc: [1, 3] }) && !samePlace(FIT, { zoom: 1, zc: [1, 2] }), '');
check('nor one at another zoom', !samePlace(FIT, { zoom: STEP, zc: null }), '');
{
  const wheel = (tab, at) => ({ tab, run: 'wheel', at });
  check('the first move goes on from nothing', !goesOn(null, wheel('plan:l1', 0)), '');
  check(`turns of the wheel ${WHEEL_RUN_MS - 100} ms apart are one move`, goesOn(wheel('plan:l1', 1000), wheel('plan:l1', 1000 + WHEEL_RUN_MS - 100)), '');
  check(`turns ${WHEEL_RUN_MS + 100} ms apart are two`, !goesOn(wheel('plan:l1', 1000), wheel('plan:l1', 1000 + WHEEL_RUN_MS + 100)), '');
  check('turns in two views are two moves', !goesOn(wheel('plan:l1', 1000), wheel('plan:l2', 1100)), '');
  check('a drag is one move however long it lasts', goesOn({ tab: 'plan:l1', run: 'drag 3', at: 0 }, { tab: 'plan:l1', run: 'drag 3', at: 60000 }), '');
  check('two drags are two moves', !goesOn({ tab: 'plan:l1', run: 'drag 3', at: 0 }, { tab: 'plan:l1', run: 'drag 4', at: 10 }), '');
  check('a wheel turn after a drag is a move of its own', !goesOn({ tab: 'plan:l1', run: 'drag 3', at: 0 }, wheel('plan:l1', 10)), '');
  check('a press of a button or a shortcut is a move of its own', !goesOn({ tab: 'plan:l1', run: undefined, at: 0 }, { tab: 'plan:l1', run: undefined, at: 10 }), '');
  let back = [];
  for (let i = 1; i <= MOST_BACK + 10; i += 1) back = movedFrom(back, { zoom: i, zc: null });
  check(`a view goes back at most ${MOST_BACK} moves, the latest ones, oldest first`, back.length === MOST_BACK && back[0].zoom === 11 && back.at(-1).zoom === MOST_BACK + 10, `${back.length} ${back[0].zoom}`);
  const before = [FIT];
  check('a move adds where the view was, and leaves the list it was given as it was', movedFrom(before, { zoom: 2, zc: null }).length === 2 && before.length === 1, '');
}

console.log(`check_nav2d: ${passed} checks passed`);
