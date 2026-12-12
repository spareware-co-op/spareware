console.log('\n   Wheel zoom, middle-button pan and zoom to fit, in a plan and a section');
// Covers: app/core/nav2d.js app/core/shortcuts.js app/core/plan.js app/core/frame.js
//   app/core/registry.js app/connect.css app/tools/views/sectionview.js app/tools/project/views.js
//   crates/construct-drawing/src/svg.rs app/tools/architecture/floor.js
// Anna opens Level 1's plan, zoomed to fit. A notch of the mouse wheel over a point off the plan's
// middle zooms it one notch (1.15 times) nearer, and the point of the model under the cursor stays under
// it; the view bar says 115%; a notch the other way takes it back. A drag with the middle button held,
// pressed on a door, moves the drawing by the amount dragged, so the point grabbed ends under the
// cursor where the drag ends, at the same zoom, and the door is neither picked nor moved. The zoom
// buttons zoom on from where the wheel left the view, about its middle. A double click of the middle
// button zooms to fit, as Zoom to fit does. A pinch, which a touchpad sends as a wheel with Ctrl, zooms
// the plan about the point between the fingers, and not the browser's page; sent as gesture events,
// the same. A touchpad's two-finger scroll, many small steps, pans the plan and does not zoom it. With Shift held a middle
// drag moves nothing; with Ctrl held it zooms about the middle of the view, not the point pressed,
// 1.2725 times nearer for 100 pixels down and back again for 100 up (01-the-page.md, section 2).
// She types the shortcuts (construct-standard 01-the-page.md, section 2): ZF, ZE and ZX zoom to fit,
// ZO and ZV zoom out by two, ZP and ZC go back a move at a time (a middle drag is one move), and ZR zooms to
// a box dragged over a door, which is neither picked nor moved, or (ZZ) to the box between two corners
// clicked; Esc gives ZR up. Letters typed into a box are not shortcuts. She makes a section and opens
// it: it opens in a tab of its own zoomed to fit, and the wheel zooms it about the cursor too. Back on
// the plan's tab the plan is where she left it, and on the section's tab the section is; closed and
// opened again from the project browser, the section is where she left it. ZA zooms both to fit. Ben's
// plan does not move: where a page looks is its own. Level 1 clicked again in the project browser, or
// another discipline's tool chosen, leaves the plan where it is, and ZP goes back as before. ZR is heard before any tool: while the floor tool
// sketches, a box dragged for ZR places no corner; over the section's mark, ZR's clicks and a double
// click pick no mark and open no section. The plan's scale is as it was after all of it. A wall is
// started, the plan panned with the middle button, and the wall finished between the two points
// clicked. The wheel over the properties palette moves no view, and a pinch there zooms nothing of the
// browser's. An elevation opens zoomed to fit and moves as a plan does.
const nvSvg = '#pv-canvas > svg.dw';
// The page draws a move in the next frame (nav2d.js batches them), so each reading of the drawing
// waits for a frame first: the page's own drawing in that frame was asked for before, and comes first.
const nvFrame = (page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => done())));
// The plan pane's viewBox as a page draws it now: x, y, width and height, in the model's mm.
const nvBox = async (page) => {
  await nvFrame(page);
  return page.evaluate((sel) => document.querySelector(sel).getAttribute('viewBox').split(/\s+/).map(Number), nvSvg);
};
const nvSameBox = (a, b) => a.length === 4 && a.every((v, i) => Math.abs(v - b[i]) <= 0.1);
// The point of the model under a point of the screen, through the drawing as it is now, and the
// drawing's pixels to a millimetre.
const nvUnder = async (page, [x, y]) => {
  await nvFrame(page);
  return page.evaluate(
    ([sel, cx, cy]) => {
      const ctm = document.querySelector(sel).getScreenCTM();
      const at = new DOMPoint(cx, cy).matrixTransform(ctm.inverse());
      return { x: at.x, y: at.y, px: ctm.a };
    },
    [nvSvg, x, y],
  );
};
// Where on screen a point of the model is drawn, through the drawing as it is now.
const nvOnPlan = async (page, x, y) => {
  await nvFrame(page);
  return page.evaluate(
    ([sel, mx, my]) => {
      const at = new DOMPoint(mx, my).matrixTransform(document.querySelector(sel).getScreenCTM());
      return { x: at.x, y: at.y };
    },
    [nvSvg, x, y],
  );
};
// How far apart on screen, in pixels, two points of the model are.
const nvApart = (a, b) => Math.hypot(a.x - b.x, a.y - b.y) * b.px;
// A notch of the wheel (1.15, read from the real program) and a press of Zoom in (1.4, to confirm).
const NV_NOTCH = 1.15;
const NV_PRESS = 1.4;
const nvZoomed = (page, zoom) => page.waitForFunction((z) => Math.abs(S.zoom - z) < 1e-6, zoom);
const nvSays = async (page) => {
  await nvFrame(page);
  return page.locator('#vbar > span').last().textContent();
};
const nvShows = (page, view, name) =>
  page.waitForFunction(
    ([sel, v, label]) => S.screen === 'plan' && S.view === v && document.querySelector(sel)?.getAttribute('aria-label') === label,
    [nvSvg, view, name],
  );
const nvLevel1 = await anna.evaluate(() => VIEWS.l1.name);
// The view each page has open when this section starts (the section before leaves a model view open,
// and the one after works in it): put back at the end.
const nvViews = await asAnna('views');
const nvFound = [];
for (const page of [anna, ben]) {
  const view = await page.evaluate(() => window.spare.openView ?? null);
  nvFound.push([page, view, nvViews.find((v) => v.id === view)?.name ?? null]);
}
for (const page of [anna, ben]) {
  await page.keyboard.press('Escape');
  await page.evaluate(() => ACT.seltool());
  await page.waitForFunction(() => S.tool === 'select');
  await page.click('button.leaf[data-act="view"][data-a="l1"]');
  await nvShows(page, 'l1', nvLevel1);
  await page.waitForFunction(() => !window.spare.openView);
  await page.waitForSelector('g.element[data-id="D-101"] .body');
  await page.evaluate(() => {
    select(null);
    ACT.vcloseothers();
  });
}
const nvFit = await anna.evaluate(() => VB.l1.map((v) => Math.round(v * 10) / 10));
const nvScale = await anna.evaluate(() => S.scale);
check(
  nvSameBox(await nvBox(anna), nvFit) && (await anna.evaluate(() => S.zoom === 1 && S.zc === null)) && (await nvSays(anna)) === 'Zoomed to fit',
  "Anna's Level 1 plan shows its whole box, zoomed to fit",
);
const nvBen = await nvBox(ben);
const nvPane = await boxOf(anna.locator('#pv-canvas'), "Anna's plan pane");
const nvAt = [nvPane.x + nvPane.width * 0.3, nvPane.y + nvPane.height * 0.35];

// A notch of the wheel towards the screen, off the plan's middle, and one back.
const nvUnderAt = await nvUnder(anna, nvAt);
await anna.mouse.move(...nvAt);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH);
const nvIn = await nvBox(anna);
check(
  Math.abs(nvIn[2] - nvFit[2] / NV_NOTCH) <= 0.1 && Math.abs(nvIn[3] - nvFit[3] / NV_NOTCH) <= 0.1,
  `a notch of the wheel zooms Anna's plan one notch, 1.15 times, nearer: ${nvFit[2]} mm across, then ${nvIn[2]} mm`,
);
const nvStill = await nvUnder(anna, nvAt);
check(
  nvApart(nvUnderAt, nvStill) <= 1,
  `and the point of the model under her cursor stays under it (${Math.round(nvUnderAt.x)}, ${Math.round(nvUnderAt.y)} mm, then ${nvApart(nvUnderAt, nvStill).toFixed(2)} px from there)`,
);
check((await nvSays(anna)) === '115%', `the view bar says how near (${await nvSays(anna)})`);
await shot(anna, 'anna-nav-plan-wheel');
await anna.mouse.wheel(0, 100);
await nvZoomed(anna, 1);
check(
  nvSameBox(await nvBox(anna), nvFit) && nvApart(nvUnderAt, await nvUnder(anna, nvAt)) <= 1,
  'a notch the other way takes the plan back to its whole box, the same point still under the cursor',
);

// A drag with the middle button held, pressed on a door: the drawing moves by the amount dragged.
const nvDoorBox = await box(anna, 'D-101');
const nvGrab = [nvDoorBox.x + nvDoorBox.width / 2, nvDoorBox.y + nvDoorBox.height / 2];
const nvDrop = [
  nvGrab[0] + (nvGrab[0] < nvPane.x + nvPane.width / 2 ? 120 : -120),
  nvGrab[1] + (nvGrab[1] < nvPane.y + nvPane.height / 2 ? 70 : -70),
];
const nvGrabbed = await nvUnder(anna, nvGrab);
const nvDoorAt = await position(anna, 'D-101');
await anna.mouse.move(...nvGrab);
await anna.mouse.down({ button: 'middle' });
for (let i = 1; i <= 10; i += 1) {
  await anna.mouse.move(nvGrab[0] + ((nvDrop[0] - nvGrab[0]) * i) / 10, nvGrab[1] + ((nvDrop[1] - nvGrab[1]) * i) / 10);
}
await anna.mouse.up({ button: 'middle' });
const nvDropped = await until(
  () => nvUnder(anna, nvDrop),
  (under) => nvApart(nvGrabbed, under) <= 1,
  'a drag with the middle button brings the point grabbed to where the drag ends',
);
check(
  nvApart(nvGrabbed, nvDropped) <= 1 && (await anna.evaluate(() => S.zoom === 1)) && Math.abs((await nvBox(anna))[2] - nvFit[2]) <= 0.1,
  `a drag of ${nvDrop[0] - nvGrab[0]} by ${nvDrop[1] - nvGrab[1]} pixels with the middle button moves Anna's plan by that much, at the same zoom`,
);
const nvAfterDrag = await anna.evaluate(() => ({ sel: S.sel, pending: window.spare.pending.length }));
check(
  nvAfterDrag.sel === null && nvAfterDrag.pending === 0 && JSON.stringify(await position(anna, 'D-101')) === JSON.stringify(nvDoorAt),
  `the door the middle button was pressed on is neither picked nor moved, and nothing is sent (${JSON.stringify(nvAfterDrag)})`,
);

// The zoom buttons go on from where the wheel left the view, about the middle of the view.
await anna.mouse.move(...nvAt);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH);
const nvWheeled = await anna.evaluate(() => S.zc);
await anna.click('#sc-plan .rb-nav [data-act="zoom"][data-a="in"]');
await nvZoomed(anna, NV_NOTCH * NV_PRESS);
const nvPressed = await anna.evaluate(() => S.zc);
check(
  Array.isArray(nvWheeled) && nvPressed[0] === nvWheeled[0] && nvPressed[1] === nvWheeled[1] && (await nvSays(anna)) === '161%',
  `after a notch of the wheel, Zoom in zooms on from there, about the middle of the view (${await nvSays(anna)})`,
);
await anna.click('#sc-plan .rb-nav [data-act="zoom"][data-a="out"]');
await nvZoomed(anna, NV_NOTCH);
check((await nvSays(anna)) === '115%', 'and Zoom out comes back to the zoom the wheel gave');

// A double click of the middle button zooms to fit.
await anna.mouse.click(...nvAt, { button: 'middle', clickCount: 2 });
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
check(
  nvSameBox(await nvBox(anna), nvFit) && (await nvSays(anna)) === 'Zoomed to fit',
  'a double click of the middle button zooms the plan to fit, as Zoom to fit does',
);

// A pinch: a touchpad sends it as a wheel with Ctrl, a small delta at a time.
const nvPinchAt = [nvPane.x + nvPane.width * 0.62, nvPane.y + nvPane.height * 0.4];
const nvPinched = await nvUnder(anna, nvPinchAt);
const nvPageZoom = await anna.evaluate(() => [window.visualViewport.scale, window.devicePixelRatio]);
await anna.mouse.move(...nvPinchAt);
await anna.keyboard.down('Control');
await anna.mouse.wheel(0, -10);
await anna.keyboard.up('Control');
await nvZoomed(anna, Math.exp(0.1));
check(
  nvApart(nvPinched, await nvUnder(anna, nvPinchAt)) <= 1,
  'a pinch zooms the plan by its own amount (e^0.1 for a delta of 10) about the point between the fingers',
);
check(
  JSON.stringify(await anna.evaluate(() => [window.visualViewport.scale, window.devicePixelRatio])) === JSON.stringify(nvPageZoom),
  "and leaves the browser's own zoom of the page as it was",
);

// A touchpad's two-finger scroll: a hundred small steps, as one swipe sends them. The plan pans by
// their sum and does not zoom (a notch's worth each would have zoomed it a hundred times).
const nvSwipeAt = [nvPane.x + nvPane.width * 0.5, nvPane.y + nvPane.height * 0.5];
const nvBeforeSwipe = await nvUnder(anna, nvSwipeAt);
const nvZoomBeforeSwipe = await anna.evaluate(() => S.zoom);
await anna.evaluate(
  ([x, y]) => {
    const target = document.elementFromPoint(x, y);
    for (let i = 0; i < 100; i += 1) {
      const init = { deltaX: -0.5, deltaY: -2, deltaMode: 0, clientX: x, clientY: y, bubbles: true, cancelable: true, wheelDeltaX: 1, wheelDeltaY: 6 };
      target.dispatchEvent(new WheelEvent('wheel', init));
    }
  },
  nvSwipeAt,
);
const nvAfterSwipe = await nvUnder(anna, [nvSwipeAt[0] + 50, nvSwipeAt[1] + 200]);
check(
  (await anna.evaluate((z) => S.zoom === z, nvZoomBeforeSwipe)) && nvApart(nvBeforeSwipe, nvAfterSwipe) <= 1,
  `a touchpad swipe of a hundred small steps pans the plan 50 by 200 pixels, by their sum, and zooms it not at all (${nvApart(nvBeforeSwipe, nvAfterSwipe).toFixed(2)} px off)`,
);
// A pinch sent as gesture events, as one browser sends it: the scale the fingers give, about them.
const nvGestureAt = [nvPane.x + nvPane.width * 0.4, nvPane.y + nvPane.height * 0.6];
const nvGestured = await nvUnder(anna, nvGestureAt);
const nvZoomBeforeGesture = await anna.evaluate(() => S.zoom);
const nvGestureLeft = await anna.evaluate(([x, y]) => {
  const target = document.elementFromPoint(x, y);
  const send = (type, scale) => {
    const event = new Event(type, { bubbles: true, cancelable: true });
    Object.defineProperties(event, { scale: { value: scale }, clientX: { value: x }, clientY: { value: y } });
    target.dispatchEvent(event);
    return event.defaultPrevented;
  };
  return [send('gesturestart', 1), send('gesturechange', 1.2), send('gesturechange', 1.5), send('gestureend', 1.5)];
}, nvGestureAt);
await nvZoomed(anna, nvZoomBeforeGesture * 1.5);
check(
  nvApart(nvGestured, await nvUnder(anna, nvGestureAt)) <= 1 && nvGestureLeft.every(Boolean),
  "a pinch sent as gesture events zooms the plan by the fingers' scale (1.5) about the point between them, and the browser zooms nothing",
);

// Ten notches of the wheel in one frame: the plan is drawn once, and only the view bar's words of how
// near change (the bar is not built again).
const nvBurst = await anna.evaluate(
  ([x, y]) =>
    new Promise((done) => {
      const svg = document.querySelector('#pv-canvas > svg.dw');
      const zoomFrom = S.zoom;
      let drawn = 0;
      const watched = new MutationObserver((changes) => {
        drawn += changes.filter((change) => change.attributeName === 'viewBox').length;
      });
      watched.observe(svg, { attributes: true, attributeFilter: ['viewBox'] });
      const barWas = renderVbar;
      let built = 0;
      renderVbar = () => {
        built += 1;
        barWas();
      };
      const target = document.elementFromPoint(x, y);
      for (let i = 0; i < 10; i += 1) {
        target.dispatchEvent(new WheelEvent('wheel', { deltaY: -100, deltaMode: 0, wheelDeltaY: 120, clientX: x, clientY: y, bubbles: true, cancelable: true }));
      }
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          watched.disconnect();
          renderVbar = barWas;
          done({ drawn, built, by: S.zoom / zoomFrom, said: [...document.querySelectorAll('#vbar > span')].at(-1).textContent, zoom: S.zoom });
        }),
      );
    }),
  nvGestureAt,
);
check(
  nvBurst.drawn === 1 && nvBurst.built === 0 && Math.abs(nvBurst.by - NV_NOTCH ** 10) < 1e-6 && nvBurst.said === `${Math.round(nvBurst.zoom * 100)}%`,
  `ten notches of the wheel in one frame zoom ten notches, draw the plan once and build the view bar no time, only its words (${JSON.stringify(nvBurst)})`,
);

// With Shift held, a middle drag moves nothing in a 2D view (it turns a 3D view).
await anna.click('#sc-plan .rb-nav [data-act="zoom"][data-a="fit"]');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
const nvMiddle = [nvPane.x + nvPane.width * 0.5, nvPane.y + nvPane.height * 0.5];
await anna.mouse.move(...nvMiddle);
await anna.keyboard.down('Shift');
await anna.mouse.down({ button: 'middle' });
for (let i = 1; i <= 5; i += 1) await anna.mouse.move(nvMiddle[0] + 24 * i, nvMiddle[1] + 14 * i);
await anna.mouse.up({ button: 'middle' });
await anna.keyboard.up('Shift');
check(
  nvSameBox(await nvBox(anna), nvFit) && (await anna.evaluate(() => S.zoom === 1 && S.zc === null)),
  'a drag with Shift and the middle button held moves nothing in the plan',
);

// With Ctrl held, a middle drag zooms smoothly about the middle of the view, not the point pressed:
// 100 pixels down 1.2725 times nearer, and the same drag up puts the view back.
const nvCtrlAt = [nvPane.x + nvPane.width * 0.3, nvPane.y + nvPane.height * 0.35];
const nvCtrlUnder = await nvUnder(anna, nvCtrlAt);
const nvMiddleUnder = await nvUnder(anna, nvMiddle);
await anna.mouse.move(...nvCtrlAt);
await anna.keyboard.down('Control');
await anna.mouse.down({ button: 'middle' });
for (let i = 1; i <= 10; i += 1) await anna.mouse.move(nvCtrlAt[0], nvCtrlAt[1] + 10 * i);
await anna.mouse.up({ button: 'middle' });
await nvZoomed(anna, 1.2725);
check(
  nvApart(nvMiddleUnder, await nvUnder(anna, nvMiddle)) <= 1 && nvApart(nvCtrlUnder, await nvUnder(anna, nvCtrlAt)) > 5 && (await nvSays(anna)) === '127%',
  'a drag 100 pixels down with Ctrl and the middle button held zooms the plan 1.2725 times nearer, about the middle of the view, not the point pressed',
);
const nvCtrlAgain = [nvCtrlAt[0], nvCtrlAt[1] + 100];
await anna.mouse.down({ button: 'middle' });
for (let i = 1; i <= 10; i += 1) await anna.mouse.move(nvCtrlAgain[0], nvCtrlAgain[1] - 10 * i);
await anna.mouse.up({ button: 'middle' });
await anna.keyboard.up('Control');
await nvZoomed(anna, 1);
check(
  nvSameBox(await nvBox(anna), nvFit) && (await anna.evaluate(() => S.zc === null)),
  'and the same drag 100 pixels up puts the plan back exactly, zoomed to fit',
);

// The zoom shortcuts, typed at the page with no Enter.
const nvType = async (letters) => {
  await anna.evaluate(() => document.activeElement?.blur());
  await anna.keyboard.type(letters);
};
for (const letters of ['zf', 'ze', 'zx']) {
  await anna.mouse.move(...nvAt);
  await anna.mouse.wheel(0, -100);
  await anna.waitForFunction(() => S.zoom > 1.1);
  await nvType(letters);
  await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
  check(nvSameBox(await nvBox(anna), nvFit) && (await nvSays(anna)) === 'Zoomed to fit', `${letters.toUpperCase()} zooms the plan to fit`);
}
await nvType('zo');
await nvZoomed(anna, 0.5);
check(
  Math.abs((await nvBox(anna))[2] - nvFit[2] * 2) <= 0.1 && (await anna.evaluate(() => S.zc === null)) && (await nvSays(anna)) === '50%',
  'ZO zooms the plan out by two, about its middle',
);
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
await nvType('zv');
await nvZoomed(anna, 0.5);
check(Math.abs((await nvBox(anna))[2] - nvFit[2] * 2) <= 0.1 && (await nvSays(anna)) === '50%', 'ZV zooms the plan out by two too, as ZO does');
// A box being typed in keeps its letters: they are not shortcuts.
await anna.evaluate(() => {
  const typing = document.createElement('input');
  typing.id = 'nv-typing';
  document.body.append(typing);
  typing.focus();
});
await anna.keyboard.type('zf');
check(
  (await anna.evaluate(() => S.zoom === 0.5 && document.querySelector('#nv-typing').value === 'zf')),
  'ZF typed into a box is text in the box, and the plan stays where it is',
);
await anna.evaluate(() => document.querySelector('#nv-typing').remove());

// ZP and ZC go back a move at a time: a turn of the wheel, a whole middle drag, a shortcut.
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
await anna.mouse.move(...nvAt);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH);
const nvWheelLeft = await nvBox(anna);
await anna.mouse.move(...nvMiddle);
await anna.mouse.down({ button: 'middle' });
for (let i = 1; i <= 8; i += 1) await anna.mouse.move(nvMiddle[0] + 10 * i, nvMiddle[1] + 5 * i);
await anna.mouse.up({ button: 'middle' });
const nvDragLeft = await until(() => nvBox(anna), (now) => !nvSameBox(now, nvWheelLeft), 'the middle drag moves the plan');
await nvType('zo');
await nvZoomed(anna, NV_NOTCH / 2);
await nvType('zp');
await nvZoomed(anna, NV_NOTCH);
check(nvSameBox(await nvBox(anna), nvDragLeft), 'ZP takes the plan back to where it was before ZO');
await nvType('zc');
check(
  nvSameBox(await until(() => nvBox(anna), (now) => nvSameBox(now, nvWheelLeft), 'ZC goes back past the middle drag'), nvWheelLeft),
  'ZC takes it back past the whole middle drag, one move however many steps it was made of',
);
await nvType('zp');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
check(nvSameBox(await nvBox(anna), nvFit), 'and ZP again past the turn of the wheel, to zoomed to fit');

// ZR: a box dragged over the door is zoomed to, and the door is neither picked nor moved.
const nvRegionWords = () => anna.evaluate(() => document.querySelector('#hint')?.textContent ?? '');
await nvType('zr');
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
check(
  (await anna.locator('#pv-canvas.nav2d-region').count()) === 1,
  `ZR: the status bar says what to do ("${await nvRegionWords()}") and the plan shows a crosshair`,
);
const nvDoorNow = await box(anna, 'D-101');
// Whole pixels, so the corners the page hears are the corners asked for.
const nvDoorMiddle = [Math.round(nvDoorNow.x + nvDoorNow.width / 2), Math.round(nvDoorNow.y + nvDoorNow.height / 2)];
const nvCorners = [
  [nvDoorMiddle[0] - 70, nvDoorMiddle[1] - 45],
  [nvDoorMiddle[0] + 70, nvDoorMiddle[1] + 45],
];
// The zoom that shows the box between two corners on screen whole and as large as the drawing lets it
// (the zoom now times the lesser of the drawing's width over the box's and its height over the box's),
// and the box's middle, in the model's mm.
// How near the plan is shown, in screen pixels a millimetre: its zoom over its fit box, as the drawing
// is fitted into the pane (meet). A new fit box (the kernel engine's drawing coming) keeps this and
// changes the zoom (refit), so ZR's result is judged by it, not by the zoom.
const nvMag = () =>
  anna.evaluate((sel) => {
    const [, , fw, fh] = VB[S.view];
    const drawing = document.querySelector(sel).getBoundingClientRect();
    const zoom = S.zoom || 1;
    return Math.min(drawing.width / (fw / zoom), drawing.height / (fh / zoom));
  }, nvSvg);
// As close as the zoom was judged before (1e-6 at about 5 times, the zooms these boxes give).
const nvNear = (a, b) => Math.abs(a / b - 1) < 2e-7;
// The plan settled: Anna has nothing unsent, every entry her page heard is applied, and no element
// is being filled again. Earlier sections leave elements whose loads and asks again can still be
// coming, and each that lands can change the plan's fit box, and with it the scale ZR zooms from
// (a box measured before it and zoomed after it does not match).
// A page loaded afresh (a run started from a saved state) is still taking the model's pieces in,
// so the plan's fit box also has to have held still a second.
const nvSettled = async (page) => {
  await page.waitForFunction(
    () => {
      const box = JSON.stringify(VB[S.view] ?? null);
      const now = performance.now();
      if (window.nvFitSeen?.box !== box) window.nvFitSeen = { box, since: now };
      return (
        now - window.nvFitSeen.since >= 1000 &&
        window.spare.pending.length === 0 &&
        [...window.spare.applying.values()].every((seqs) => seqs.size === 0) &&
        ![...window.spare.elements.values()].some((piece) => piece.filling)
      );
    },
    null,
    { timeout: 30000, polling: 100 },
  );
};
// ZR to the box between two screen points: how near the plan will be, and the model point at its
// middle, measured on a settled plan.
const nvRegionOf = async ([first, second]) => {
  await nvSettled(anna);
  const [a, b] = [await nvUnder(anna, first), await nvUnder(anna, second)];
  const now = await anna.evaluate((sel) => {
    const drawing = document.querySelector(sel).getBoundingClientRect();
    return { zoom: S.zoom, width: drawing.width, height: drawing.height };
  }, nvSvg);
  const mag = await nvMag();
  const wanted = Math.min(now.width / Math.abs(second[0] - first[0]), now.height / Math.abs(second[1] - first[1]));
  const zoom = Math.min(100, Math.max(0.25, now.zoom * wanted));
  const fit = await anna.evaluate(() => ({ view: S.view, box: VB[S.view] }));
  return { mag: (mag * zoom) / now.zoom, middle: [(a.x + b.x) / 2, (a.y + b.y) / 2], fit };
};
// Waits until the plan is shown as near as `region` says.
const nvZoomedToRegion = async (region) => {
  let mag = null;
  for (let tries = 0; tries < 60; tries += 1) {
    mag = await nvMag();
    if (nvNear(mag, region.mag)) return mag;
    await ben.waitForTimeout(100);
  }
  const fit = await anna.evaluate(() => ({ view: S.view, box: VB[S.view], zoom: S.zoom, zc: S.zc, pieces: window.spare.elements.size }));
  throw new Error(`FAILED: the plan is zoomed to the box (${region.mag} px a mm; it shows ${mag} px a mm; the fit when measured ${JSON.stringify(region.fit)}, now ${JSON.stringify(fit)})`);
};
// Whether the plan shows a region: how near, and its viewBox's middle at the region's.
const nvShowsRegion = async (region) => {
  const [x, y, w, h] = await nvBox(anna);
  return nvNear(await nvMag(), region.mag) && Math.abs(x + w / 2 - region.middle[0]) <= 0.15 && Math.abs(y + h / 2 - region.middle[1]) <= 0.15;
};
const nvDragged = await nvRegionOf(nvCorners);
const nvDoorBefore = await position(anna, 'D-101');
await anna.mouse.move(...nvCorners[0]);
await anna.mouse.down();
for (let i = 1; i <= 8; i += 1) {
  await anna.mouse.move(nvCorners[0][0] + (140 * i) / 8, nvCorners[0][1] + (90 * i) / 8);
}
check((await anna.locator('.nav2d-box').count()) === 1, 'the box is drawn as it is dragged');
await shot(anna, 'anna-nav-zoom-region-box');
await anna.mouse.up();
await nvZoomedToRegion(nvDragged);
check(await nvShowsRegion(nvDragged), `the plan is zoomed to the box dragged, whole and at its middle (${Math.round(nvDragged.mag * 1000) / 1000} px a mm)`);
const nvAfterRegion = await anna.evaluate(() => ({ sel: S.sel, pending: window.spare.pending.length, tool: S.tool }));
check(
  nvAfterRegion.sel === null && nvAfterRegion.pending === 0 && JSON.stringify(await position(anna, 'D-101')) === JSON.stringify(nvDoorBefore),
  `the door the box was dragged over is neither picked nor moved, and nothing is sent (${JSON.stringify(nvAfterRegion)})`,
);
check(
  !(await nvRegionWords()).startsWith('Zoom in region') && (await anna.locator('.nav2d-box, #pv-canvas.nav2d-region').count()) === 0,
  'and ZR is over: the status bar says what it said before, and the box and the crosshair are gone',
);
// The other way: two corners clicked.
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
const nvClicked = [
  [Math.round(nvPane.x + nvPane.width * 0.42), Math.round(nvPane.y + nvPane.height * 0.4)],
  [Math.round(nvPane.x + nvPane.width * 0.66), Math.round(nvPane.y + nvPane.height * 0.62)],
];
const nvClickedRegion = await nvRegionOf(nvClicked);
// ZZ is Zoom in region too.
await nvType('zz');
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.startsWith('Zoom in region')).catch(async (error) => {
  const seen = await anna.evaluate(() => ({
    hint: document.querySelector('#hint')?.textContent ?? null,
    screen: S.screen,
    view: S.view,
    tool: S.tool,
    focus: document.activeElement ? `${document.activeElement.localName}#${document.activeElement.id}.${document.activeElement.className}` : null,
    dialog: !document.querySelector('#dlg')?.hidden,
  }));
  throw new Error(`FAILED: ZZ starts Zoom in region (${error.message.split('\n')[0]}; the page shows ${JSON.stringify(seen)})`);
});
await anna.mouse.click(...nvClicked[0]);
await anna.mouse.click(...nvClicked[1]);
await nvZoomedToRegion(nvClickedRegion);
check(
  (await nvShowsRegion(nvClickedRegion)) && (await anna.evaluate(() => S.sel === null && window.spare.pending.length === 0)),
  'ZZ with two corners clicked zooms the plan to the box between them, picking nothing, as ZR does',
);
// Esc gives ZR up, and the plan stays where it is.
const nvBeforeEsc = await nvBox(anna);
await nvType('zr');
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => !document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
check(
  (await anna.locator('#pv-canvas.nav2d-region').count()) === 0 && nvSameBox(await nvBox(anna), nvBeforeEsc),
  'Esc gives ZR up, and the plan stays where it is',
);

// The plan given a place of its own, then a section opened in a tab of its own.
await anna.click('#sc-plan .rb-nav [data-act="zoom"][data-a="fit"]');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
await anna.mouse.move(...nvAt);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH);
const nvPlanLeft = await nvBox(anna);
const nvSection = { view: 'VS-nav', name: 'Wheel section' };
await anna.evaluate(
  ({ view, name }) =>
    window.spare.edit('view.create', { view, kind: 'section', name, look: 'left', depth: '8000 mm', from: { x: '1000 mm', y: '5000 mm' }, to: { x: '9000 mm', y: '5000 mm' } }),
  nvSection,
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === nvSection.view), "Anna's section for the wheel is made");
await anna.evaluate(() => {
  const group = document.querySelector('#browser details[data-k="Views"]');
  if (group) group.open = true;
});
await anna.locator(`#browser button.leaf[data-act="stackview"][data-a="${nvSection.view}"]`).click();
await nvShows(anna, `sec-${nvSection.view}`, nvSection.name);
// Its picture, or the server's words for why there is none, has come: its box is the one it keeps.
await anna.waitForFunction(() => !document.querySelector('[data-section-note]')?.textContent.includes('Drawing the view'));
const nvSecFit = await nvBox(anna);
check(
  (await anna.evaluate(() => S.zoom === 1 && S.zc === null)) && nvSameBox(nvSecFit, await anna.evaluate(() => VB[S.view].map((v) => Math.round(v * 10) / 10))),
  "the section opens in a tab of its own, zoomed to fit, not at the plan's zoom",
);
const nvSecAt = [nvPane.x + nvPane.width * 0.4, nvPane.y + nvPane.height * 0.55];
const nvSecUnder = await nvUnder(anna, nvSecAt);
await anna.mouse.move(...nvSecAt);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH ** 2);
const nvSecLeft = await nvBox(anna);
check(
  Math.abs(nvSecLeft[2] - nvSecFit[2] / NV_NOTCH ** 2) <= 0.1 && nvApart(nvSecUnder, await nvUnder(anna, nvSecAt)) <= 1,
  'two notches over the section zoom it two notches nearer, the point of the view under the cursor staying under it',
);
await shot(anna, 'anna-nav-section-zoomed');
// The section's lines, where the server drew a picture (the kernel engine), keep their width on screen
// at this zoom as at fit: each is drawn non-scaling, its width in pixels.
const nvSecLines = await anna.evaluate(() =>
  [...document.querySelectorAll('#pv-canvas g.drawn line, #pv-canvas g.drawn path[stroke-width]')].map((line) => [
    getComputedStyle(line).vectorEffect,
    Number(line.getAttribute('stroke-width')),
  ]),
);
check(
  // Only the kernel engine's server draws a section's picture; on it there are lines to judge.
  (process.env.STACK_GEOMETRY !== 'kernel' || nvSecLines.length > 0) &&
    nvSecLines.every(([effect, width]) => effect === 'non-scaling-stroke' && width > 0 && width < 10),
  `the section's ${nvSecLines.length} drawn lines keep their width on screen however near it is zoomed (non-scaling, a few pixels wide)`,
);

// Each tab keeps its own zoom and place.
await anna.click('#vtabs button[data-act="vtab"][data-a="plan:l1"]');
await nvShows(anna, 'l1', nvLevel1);
check(
  nvSameBox(await nvBox(anna), nvPlanLeft) && (await anna.evaluate(() => Math.abs(S.zoom - 1.15) < 1e-9)),
  "back on the plan's tab, the plan is where Anna left it, a notch nearer about her point",
);
await anna.click(`#vtabs button[data-act="vtab"][data-a="plan:sec-${nvSection.view}"]`);
await nvShows(anna, `sec-${nvSection.view}`, nvSection.name);
check(
  nvSameBox(await nvBox(anna), nvSecLeft) && (await anna.evaluate((z) => Math.abs(S.zoom - z) < 1e-9, NV_NOTCH ** 2)),
  "and on the section's tab, the section is where she left it, two notches nearer",
);

// A view closed and opened again opens where it was left.
const nvSecTab = `plan:sec-${nvSection.view}`;
await anna.click('#vtabs button[data-act="vtab"][data-a="plan:l1"]');
await nvShows(anna, 'l1', nvLevel1);
await anna.click(`#vtabs button[data-act="vclose"][data-a="${nvSecTab}"]`);
await anna.waitForFunction((tab) => !OPEN.includes(tab), nvSecTab);
await anna.locator(`#browser button.leaf[data-act="stackview"][data-a="${nvSection.view}"]`).click();
await nvShows(anna, `sec-${nvSection.view}`, nvSection.name);
await anna.waitForFunction(() => !document.querySelector('[data-section-note]')?.textContent.includes('Drawing the view'));
check(
  nvSameBox(await nvBox(anna), nvSecLeft) && (await anna.evaluate((z) => Math.abs(S.zoom - z) < 1e-9, NV_NOTCH ** 2)),
  'closed and opened again from the project browser, the section is where Anna left it',
);

// The section's fit box grows, as when its picture comes again larger after an edit: the zoomed section
// keeps the point under the cursor and its magnification, and the same when the box shrinks back.
const nvSecKeep = await nvUnder(anna, nvSecAt);
const nvSecOther = await nvUnder(anna, [nvSecAt[0] + 150, nvSecAt[1] - 90]);
// The box the section's picture gave, put back after: ZA below fits the section to it.
const nvSecBox = await anna.evaluate(() => [...VB[S.view]]);
const nvSecGrown = [nvSecBox[0] - nvSecBox[2] * 0.2, nvSecBox[1] - nvSecBox[3] * 0.1, nvSecBox[2] * 1.5, nvSecBox[3] * 1.5];
for (const [grow, to] of [[1.5, nvSecGrown], [1 / 1.5, nvSecBox]]) {
  await anna.evaluate((box) => {
    VB[S.view] = box;
    refresh();
  }, to);
  // Two frames: the plan pane draws in the next one.
  await anna.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const nvSecNow = await nvUnder(anna, nvSecAt);
  check(
    nvApart(nvSecKeep, nvSecNow) <= 1 && Math.abs(nvSecNow.px - nvSecKeep.px) <= nvSecKeep.px * 1e-6 && nvApart(nvSecOther, await nvUnder(anna, [nvSecAt[0] + 150, nvSecAt[1] - 90])) <= 1,
    `the section's fit box ${grow > 1 ? 'grows' : 'shrinks back'}: the point under the cursor and the magnification stay (${nvSecKeep.px.toFixed(5)} then ${nvSecNow.px.toFixed(5)} px a mm)`,
  );
}

// ZA: every open view zoomed to fit, the one shown and the one in the other tab.
await nvType('za');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
check(nvSameBox(await nvBox(anna), nvSecFit), 'ZA zooms the section shown to fit');
await anna.click('#vtabs button[data-act="vtab"][data-a="plan:l1"]');
await nvShows(anna, 'l1', nvLevel1);
check(
  nvSameBox(await nvBox(anna), nvFit) && (await anna.evaluate(() => S.zoom === 1 && S.zc === null)),
  "and the plan in the other tab, which was a notch nearer, too",
);
check(nvSameBox(await nvBox(ben), nvBen), "Ben's plan has not moved: where a page looks is its own");

// The open view clicked again in the project browser, or another discipline's tool chosen, leaves the
// view where it is, and its way back as it was.
const nvFrames = () => anna.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
await anna.mouse.move(...nvAt);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH);
const nvKeepBox = await nvBox(anna);
await anna.click('button.leaf[data-act="view"][data-a="l1"]');
await nvShows(anna, 'l1', nvLevel1);
await nvFrames();
check(
  nvSameBox(await nvBox(anna), nvKeepBox) && (await anna.evaluate(() => Math.abs(S.zoom - 1.15) < 1e-9)),
  'Level 1 clicked again in the project browser while it is open: the plan stays where it is, a notch nearer',
);
await anna.evaluate(() => {
  DISC = 'structure';
  renderDisc();
});
await anna.evaluate(() => ACT.dtool({ dataset: { a: 'architecture:floor' } }));
await anna.waitForFunction(() => S.tool === 'floor' && DISC === 'architecture');
await nvFrames();
check(
  nvSameBox(await nvBox(anna), nvKeepBox) && (await anna.evaluate(() => Math.abs(S.zoom - 1.15) < 1e-9)),
  "another discipline's tool chosen: the plan stays where it is",
);
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await nvType('zp');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
check(nvSameBox(await nvBox(anna), nvFit), 'and ZP still goes back past the turn of the wheel, to zoomed to fit');

// ZR is heard before every tool: while the floor tool sketches, a box dragged for ZR is zoomed to and
// places no corner (the floor tool hears presses on the document, before the plan does).
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:floor"]');
await anna.waitForSelector('#pv-side [data-floor-sketch="empty"]');
await nvType('zr');
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
const nvSketchBox = [
  [Math.round(nvPane.x + nvPane.width * 0.35), Math.round(nvPane.y + nvPane.height * 0.35)],
  [Math.round(nvPane.x + nvPane.width * 0.6), Math.round(nvPane.y + nvPane.height * 0.55)],
];
const nvSketchRegion = await nvRegionOf(nvSketchBox);
await anna.mouse.move(...nvSketchBox[0]);
await anna.mouse.down();
for (let i = 1; i <= 8; i += 1) {
  await anna.mouse.move(
    nvSketchBox[0][0] + ((nvSketchBox[1][0] - nvSketchBox[0][0]) * i) / 8,
    nvSketchBox[0][1] + ((nvSketchBox[1][1] - nvSketchBox[0][1]) * i) / 8,
  );
}
await anna.mouse.up();
await nvZoomedToRegion(nvSketchRegion);
check(
  (await nvShowsRegion(nvSketchRegion)) &&
    (await anna.locator('#pv-canvas .floor-sketch').count()) === 0 &&
    (await anna.locator('#pv-side [data-floor-sketch="empty"]').count()) === 1 &&
    (await anna.evaluate(() => S.tool === 'floor' && window.spare.pending.length === 0)),
  'ZR while the floor tool sketches zooms to the box dragged, places no corner, and leaves the floor tool running',
);
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);

// ZR over a section mark: the presses pick no mark and open no section, a double click on it neither.
// The middle of the section's head on screen, in the drawing. The fit takes in the elements and not
// the marks, so the head can lie past the drawing's edge (it did under an options bar, which makes
// the drawing shorter): then the plan is panned with the middle button to bring it a third of the
// way into the drawing, at the same zoom.
const nvHeadInView = async () => {
  await nvSettled(anna);
  const headOf = async () => {
    const box = await boxOf(anna.locator(`g.secmark[data-section="${nvSection.view}"] [data-section-head]`), "the wheel section's head");
    return [Math.round(box.x + box.width / 2), Math.round(box.y + box.height / 2)];
  };
  const head = await headOf();
  const drawing = await anna.locator(nvSvg).boundingBox();
  const inside = head[0] > drawing.x + 20 && head[0] < drawing.x + drawing.width - 20 && head[1] > drawing.y + 20 && head[1] < drawing.y + drawing.height - 20;
  if (inside) return head;
  const to = [drawing.x + drawing.width / 3, drawing.y + drawing.height / 3];
  const grab = [drawing.x + drawing.width / 2, drawing.y + drawing.height / 2];
  const zoomWas = await anna.evaluate(() => S.zoom);
  await anna.mouse.move(...grab);
  await anna.mouse.down({ button: 'middle' });
  for (let i = 1; i <= 10; i += 1) await anna.mouse.move(grab[0] + ((to[0] - head[0]) * i) / 10, grab[1] + ((to[1] - head[1]) * i) / 10);
  await anna.mouse.up({ button: 'middle' });
  await anna.evaluate(() => document.activeElement?.blur());
  await nvSettled(anna);
  const now = await headOf();
  check(
    Math.abs(now[0] - to[0]) <= 3 && Math.abs(now[1] - to[1]) <= 3 && (await anna.evaluate(() => S.zoom)) === zoomWas,
    `a middle drag brings the section's head, past the drawing's edge, into it at the same zoom (${JSON.stringify({ head, now, drawing })})`,
  );
  return now;
};
let nvOnMark = await nvHeadInView();
// The second corner where nothing is drawn (no element, mark or datum under it, inside the drawing),
// well off the head, so only the first corner is on a mark (an elevation an earlier section left can
// run anywhere on Level 1). Below and to the right first, then the other three ways: the head can sit
// near the drawing's bottom or right edge (a shorter drawing, under an options bar, leaves no room below).
const nvMarkCorner = await anna.evaluate(
  ({ sel, from }) => {
    const box = document.querySelector(sel).getBoundingClientRect();
    const bare = (x, y) =>
      x > box.left + 8 && y > box.top + 8 && x < box.right - 8 && y < box.bottom - 8 && !document.elementsFromPoint(x, y).some((el) => el.closest?.('g.secmark, [data-datum], [data-id]'));
    for (const [sx, sy] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) {
      for (let dy = 60; dy <= 240; dy += 10) {
        for (let dx = 90; dx <= 300; dx += 10) {
          const [x, y] = [from[0] + sx * dx, from[1] + sy * dy];
          if ([0, 6, -6].every((ox) => [0, 6, -6].every((oy) => bare(x + ox, y + oy)))) return [x, y];
        }
      }
    }
    return { none: true, head: from, drawing: [box.left, box.top, box.right, box.bottom].map(Math.round) };
  },
  { sel: nvSvg, from: nvOnMark },
);
check(Array.isArray(nvMarkCorner), `Level 1 has a place with nothing drawn off the section's head for ZR's second corner (${JSON.stringify(nvMarkCorner)})`);
const nvMarkRegion = await nvRegionOf([nvOnMark, nvMarkCorner]);
await nvType('zr');
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
// What of ZR's presses reaches the page past it: heard on the window after ZR's own listeners, which
// stop every press they take, so this hears only presses ZR let through.
await anna.evaluate(() => {
  window.nvThrough = [];
  for (const kind of ['pointerdown', 'mousedown', 'click', 'dblclick']) {
    window.addEventListener(
      kind,
      (event) => {
        const el = event.target;
        window.nvThrough?.push(`${kind} on ${el?.localName ?? '?'}${el?.closest?.('g.secmark') ? ` in mark ${el.closest('g.secmark').dataset.section}` : ''}`);
      },
      true,
    );
  }
});
await anna.mouse.click(...nvOnMark);
await anna.mouse.click(...nvMarkCorner);
const nvAfterCorners = await anna.evaluate(() => ({ view: S.view, through: window.nvThrough }));
check(
  nvAfterCorners.view === 'l1' && nvAfterCorners.through.length === 0,
  `ZR takes both corners clicked, the first on the section's mark: none reaches the plan, and Level 1 is still shown (${JSON.stringify(nvAfterCorners)})`,
);
await nvZoomedToRegion(nvMarkRegion);
check(
  (await nvShowsRegion(nvMarkRegion)) && (await anna.evaluate((v) => S.sel === null && S.view === v, 'l1')),
  "ZR's first corner clicked on a section mark picks no mark: the plan is zoomed to the box, nothing selected",
);
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
nvOnMark = await nvHeadInView();
const nvTabsBefore = await anna.locator('#vtabs button[data-act="vtab"]').count();
await nvType('zr');
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
await anna.mouse.dblclick(...nvOnMark);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => !document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
check(
  (await anna.evaluate((v) => S.sel === null && S.view === v && S.zoom === 1, 'l1')) && (await anna.locator('#vtabs button[data-act="vtab"]').count()) === nvTabsBefore,
  'a double click on the section mark while ZR waits for its corners opens no section and picks nothing',
);
// The same with its second press held longer than a double click takes: the browser still counts the
// two clicks as one double click (it counts from the presses), and it is ZR's all the same.
await nvType('zr');
await anna.waitForFunction(() => document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
await anna.evaluate(() => {
  window.nvThrough = [];
});
await anna.mouse.move(...nvOnMark);
await anna.mouse.down();
await anna.mouse.up();
await anna.mouse.down({ clickCount: 2 });
await anna.waitForTimeout(800); // the press held, as a person's slow second press is
await anna.mouse.up({ clickCount: 2 });
const nvHeldThrough = await anna.evaluate(() => window.nvThrough);
await anna.keyboard.press('Escape');
await anna.waitForFunction(() => !document.querySelector('#hint')?.textContent.startsWith('Zoom in region'));
const nvAfterHeld = await anna.evaluate(() => ({ sel: S.sel, view: S.view, zoom: S.zoom }));
check(
  nvAfterHeld.sel === null &&
    nvAfterHeld.view === 'l1' &&
    nvAfterHeld.zoom === 1 &&
    nvHeldThrough.length === 0 &&
    (await anna.locator('#vtabs button[data-act="vtab"]').count()) === nvTabsBefore,
  `a double click on the section mark whose second press is held while ZR waits opens no section and picks nothing (${JSON.stringify({ ...nvAfterHeld, through: nvHeldThrough })})`,
);
await anna.evaluate(() => {
  window.nvThrough = null;
});
// Back to the fit, as the wall below looks for bare paper over the whole level.
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);

// Zooming never changes the view's scale: the plan's scale is what it was before all of the above.
check(
  (await anna.evaluate(() => S.scale)) === nvScale && (await anna.locator('#pv-scale').inputValue()) === nvScale,
  `zooming and panning have left the plan's scale as it was (${nvScale})`,
);

// A wall started, the plan panned with the middle button mid-draw, and the wall finished: the drag
// moves the view and not the wall, and the wall runs between the two points of the model clicked.
await anna.locator('#ribbon [role="tab"]', { hasText: 'Architecture' }).click();
await anna.click('#ribbon [data-act="dtool"][data-a="architecture:wall"]');
await anna.waitForFunction(() => S.tool === 'wall');
const nvWallsBefore = await anna.evaluate(() => [...window.spare.elements.keys()]);
// Where nothing is drawn: a 3 m run of Level 1 whose line, and 300 mm to each side of it, show the
// paper alone, so neither click lands on what earlier sections left there (a door's outline took
// the end click once, and the wall tool picks or snaps to what is under it).
await nvSettled(anna);
const nvFree = await anna.evaluate((sel) => {
  const svg = document.querySelector(sel);
  const ctm = svg.getScreenCTM();
  const [bx, by, bw, bh] = VB[S.view];
  const box = svg.getBoundingClientRect();
  // Inside the drawing, and nothing at any depth under the point that a wall's click could land on
  // (a tool's press layer or the paper may lie on top): no wall, door, window, column, mark, grid or
  // note. A floor, room, ceiling, area or site tile under it is the ground a wall stands on.
  const ground = new Set(['floor', 'room', 'ceiling', 'area', 'site', 'tile', 'roof']);
  const bare = (mx, my) => {
    const at = new DOMPoint(mx, my).matrixTransform(ctm);
    if (at.x < box.left + 4 || at.x > box.right - 4 || at.y < box.top + 4 || at.y > box.bottom - 4) return false;
    return !document.elementsFromPoint(at.x, at.y).some((el) => {
      if (el.closest?.('g.secmark, [data-datum]')) return true;
      const id = el.closest?.('[data-id]')?.getAttribute('data-id');
      if (!id) return false;
      const kind = window.spare.elements.get(id)?.el?.kind ?? '';
      return !ground.has(kind);
    });
  };
  const step = (v) => Math.round(v / 100) * 100;
  for (let fy = 0.05; fy <= 0.95; fy += 0.05) {
    for (let fx = 0; fx <= 0.7; fx += 0.05) {
      const y = step(by + bh * fy);
      const x0 = step(bx + bw * fx);
      const x1 = x0 + 3000;
      let ok = x1 < bx + bw;
      for (let t = 0; ok && t <= 1; t += 0.02) {
        const x = x0 + (x1 - x0) * t;
        ok = bare(x, y) && bare(x, y - 300) && bare(x, y + 300);
      }
      if (ok) return [[x0, y], [x1, y]];
    }
  }
  return null;
}, nvSvg);
check(nvFree !== null, `Level 1 has a 3 m run where nothing is drawn for the wall (${JSON.stringify(nvFree)})`);
const nvWallFrom = await nvOnPlan(anna, ...nvFree[0]);
await anna.mouse.click(nvWallFrom.x, nvWallFrom.y);
await anna.waitForFunction(() => Boolean(S.pend));
const nvMidDraw = await nvBox(anna);
await anna.mouse.move(nvMiddle[0], nvMiddle[1]);
await anna.mouse.down({ button: 'middle' });
for (let i = 1; i <= 8; i += 1) await anna.mouse.move(nvMiddle[0] + 15 * i, nvMiddle[1] + 8 * i);
await anna.mouse.up({ button: 'middle' });
await until(() => nvBox(anna), (now) => !nvSameBox(now, nvMidDraw), 'the middle drag mid-draw moves the plan');
check(
  (await anna.evaluate(() => Boolean(S.pend) && S.tool === 'wall' && window.spare.pending.length === 0)),
  'a middle drag mid-draw pans the plan, and the wall being drawn waits for its end',
);
await nvFrame(anna);
const nvWallTo = await nvOnPlan(anna, ...nvFree[1]);
// What Anna's page asks the server for, in order, from the click that ends the wall.
await anna.evaluate(() => {
  const asks = (window.nvAsks = []);
  const was = window.fetch;
  window.nvFetchWas = was;
  window.fetch = (...args) => {
    asks.push(String(args[0]?.url ?? args[0]));
    return was(...args);
  };
});
await anna.mouse.click(nvWallTo.x, nvWallTo.y);
// What the wall tool holds once the click is heard: the wall is sent, or why not. With Chain ticked
// (the options bar's default) the wall's end is held as the next wall's start; without, nothing is.
const nvDone = (held) => !held.pend || (Math.abs(held.pend[0] - nvFree[1][0]) <= 5 && Math.abs(held.pend[1] - nvFree[1][1]) <= 5);
let nvEnded = null;
for (let tries = 0; tries < 40; tries += 1) {
  nvEnded = await anna.evaluate(([x, y]) => {
    const under = document.elementFromPoint(x, y);
    return {
      pend: S.pend,
      points: window.spare.wallTool?.points ?? null,
      tool: S.tool,
      pending: window.spare.pending.length,
      problem: document.querySelector('[data-problem="wall-draw"]')?.textContent ?? '',
      under: under ? `${under.localName}#${under.id}.${String(under.className?.baseVal ?? under.className)}` : null,
    };
  }, [nvWallTo.x, nvWallTo.y]);
  if (nvDone(nvEnded) && nvEnded.pending === 0) break;
  await anna.waitForTimeout(250);
}
check(nvDone(nvEnded) && nvEnded.problem === '', `the click after the pan ends the wall, and the server takes it (${JSON.stringify(nvEnded)})`);
// The wall is sent once the wall types are in hand and comes back through the log; on a loaded
// runner that has taken longer than the shared until() waits, so this waits up to 30 s and, if it
// never comes, says what the page shows instead.
const nvNewWall = (before) => [...window.spare.elements.keys()].find((id) => !before.includes(id) && window.spare.elements.get(id).el.kind === 'wall') ?? null;
const nvCame = await anna.waitForFunction(nvNewWall, nvWallsBefore, { timeout: 30000 }).then(() => true, () => false);
if (!nvCame) {
  const said = await anna.evaluate(() => ({ problem: document.querySelector('[data-problem="wall-draw"]')?.textContent ?? '', toast: document.querySelector('#toast-m')?.textContent ?? '', pending: window.spare.pending.length, pend: S.pend }));
  throw new Error(`FAILED: the wall finished after the pan is made (${JSON.stringify(said)})`);
}
const nvWallId = await anna.evaluate(nvNewWall, nvWallsBefore);
// A wall drawn has every wall that reads records filled again (fifty in this model), and the browser
// sends a few asks at a time: the new wall's own filling is asked first, so it does not wait behind
// them (it reached the page about 6 s after the server took it on a shared runner).
const nvAsked = await anna.evaluate(() => {
  window.fetch = window.nvFetchWas;
  return window.nvAsks.map((url) => url.match(/\/filled\/([^/?]+)/)?.[1]).filter(Boolean);
});
check(
  nvAsked[0] === nvWallId && nvAsked.length > 1,
  `Anna's page asks for the new wall's filling before it asks again for the other walls' (${nvAsked.indexOf(nvWallId)} of ${nvAsked.length} asks before it)`,
);
// The loads those asks waited for are let go once in: one kept would hold every later ask behind
// it, and the list would grow with each entry.
await until(
  () => anna.evaluate(() => window.spare.loadsAhead.size),
  (held) => held === 0,
  "the loads Anna's asks waited for are let go once they are in",
);
const nvWallEnds = await anna.evaluate(
  (id) => ['start', 'end'].map((end) => window.spare.elements.get(id).el.recipe.args[end].map((v) => Number(String(v).split(':').pop()) / 6400)),
  nvWallId,
);
check(
  Math.abs(nvWallEnds[0][0] - nvFree[0][0]) <= 5 &&
    Math.abs(nvWallEnds[0][1] - nvFree[0][1]) <= 5 &&
    Math.abs(nvWallEnds[1][0] - nvFree[1][0]) <= 5 &&
    Math.abs(nvWallEnds[1][1] - nvFree[1][1]) <= 5,
  `the wall runs from the point clicked before the pan to the one clicked after it (${JSON.stringify(nvWallEnds)})`,
);
await anna.keyboard.press('Escape');
await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.waitForFunction(() => S.tool === 'select');
await anna.waitForFunction(() => window.spare.steps.undo?.cmd === 'wall.draw');
await anna.click('#qat [data-act="stackundo"]:not([aria-disabled="true"])');
await anna.waitForFunction((id) => !window.spare.elements.has(id), nvWallId);
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);

// The wheel over the properties palette: it is the palette's, and the plan does not move; with Ctrl
// (as a pinch comes) the browser's own zoom of the page does not change either.
const nvSide = await boxOf(anna.locator('#pv-side'), 'the properties palette');
const nvOnSide = [nvSide.x + nvSide.width / 2, nvSide.y + Math.min(nvSide.height / 2, 200)];
const nvPageBefore = await anna.evaluate(() => [window.visualViewport.scale, window.devicePixelRatio]);
const nvPlanBefore = await nvBox(anna);
await anna.mouse.move(...nvOnSide);
await anna.mouse.wheel(0, -100);
await anna.keyboard.down('Control');
await anna.mouse.wheel(0, -100);
await anna.mouse.wheel(0, -20);
await anna.keyboard.up('Control');
const nvPinchKept = await anna.evaluate(([x, y]) => {
  const target = document.elementFromPoint(x, y);
  const pinch = new WheelEvent('wheel', { deltaY: -20, ctrlKey: true, clientX: x, clientY: y, bubbles: true, cancelable: true });
  target.dispatchEvent(pinch);
  const gesture = new Event('gesturestart', { bubbles: true, cancelable: true });
  target.dispatchEvent(gesture);
  return [pinch.defaultPrevented, gesture.defaultPrevented];
}, nvOnSide);
check(
  nvSameBox(await nvBox(anna), nvPlanBefore) &&
    (await anna.evaluate(() => S.zoom === 1 && S.zc === null)) &&
    JSON.stringify(await anna.evaluate(() => [window.visualViewport.scale, window.devicePixelRatio])) === JSON.stringify(nvPageBefore) &&
    nvPinchKept.every(Boolean),
  `the wheel over the properties palette moves no view, and a pinch there zooms nothing of the browser's (${JSON.stringify(nvPinchKept)})`,
);

// An elevation: it opens zoomed to fit, and the wheel, a middle drag and ZF move it as they move a plan.
const nvElevation = { view: 'VE-nav', name: 'Wheel elevation' };
await anna.evaluate(
  ({ view, name }) =>
    window.spare.edit('view.elevation.create', { view, name, face: 'south', from: { x: '-1000 mm', y: '-3000 mm' }, width: '14000 mm', depth: '20000 mm' }),
  nvElevation,
);
await until(() => asAnna('views'), (all) => all.some((v) => v.id === nvElevation.view), "Anna's elevation for the wheel is made");
await anna.evaluate(() => {
  const group = document.querySelector('#browser details[data-k="Views"]');
  if (group) group.open = true;
});
await anna.locator(`#browser button.leaf[data-act="stackview"][data-a="${nvElevation.view}"]`).click();
await nvShows(anna, `sec-${nvElevation.view}`, nvElevation.name);
await anna.waitForFunction(() => !document.querySelector('[data-section-note]')?.textContent.includes('Drawing the view'));
const nvElevFit = await nvBox(anna);
check((await anna.evaluate(() => S.zoom === 1 && S.zc === null)), 'the elevation opens in a tab of its own, zoomed to fit');
const nvElevAt = [nvPane.x + nvPane.width * 0.35, nvPane.y + nvPane.height * 0.45];
const nvElevUnder = await nvUnder(anna, nvElevAt);
await anna.mouse.move(...nvElevAt);
await anna.mouse.wheel(0, -100);
await nvZoomed(anna, NV_NOTCH);
check(nvApart(nvElevUnder, await nvUnder(anna, nvElevAt)) <= 1, 'a notch over the elevation zooms it a notch nearer about the cursor');
await shot(anna, 'anna-nav-elevation-zoomed');
const nvElevGrab = await nvUnder(anna, nvMiddle);
await anna.mouse.move(...nvMiddle);
await anna.mouse.down({ button: 'middle' });
for (let i = 1; i <= 6; i += 1) await anna.mouse.move(nvMiddle[0] - 10 * i, nvMiddle[1] + 6 * i);
await anna.mouse.up({ button: 'middle' });
check(
  nvApart(nvElevGrab, await until(() => nvUnder(anna, [nvMiddle[0] - 60, nvMiddle[1] + 36]), (under) => nvApart(nvElevGrab, under) <= 1, 'the elevation is panned')) <= 1,
  'a middle drag pans the elevation by the amount dragged',
);
await nvType('zf');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
check(nvSameBox(await nvBox(anna), nvElevFit), 'and ZF zooms it to fit again');
await anna.click(`#vtabs button[data-act="vclose"][data-a="plan:sec-${nvElevation.view}"]`);
await anna.waitForFunction((tab) => !OPEN.includes(tab), `plan:sec-${nvElevation.view}`);
await anna.evaluate((view) => window.spare.edit('view.delete', { view }), nvElevation.view);
await until(() => asAnna('views'), (all) => !all.some((v) => v.id === nvElevation.view), "Anna's elevation for the wheel is deleted again");
await anna.click('#vtabs button[data-act="vtab"][data-a="plan:l1"]');
await nvShows(anna, 'l1', nvLevel1);

// Left as it was found: the plan zoomed to fit, one tab, and the section deleted.
await anna.click('#sc-plan .rb-nav [data-act="zoom"][data-a="fit"]');
await anna.waitForFunction(() => S.zoom === 1 && S.zc === null);
await anna.evaluate((view) => {
  ACT.vcloseothers();
  window.spare.edit('view.delete', { view });
}, nvSection.view);
await until(() => asAnna('views'), (all) => !all.some((v) => v.id === nvSection.view), "Anna's section for the wheel is deleted again");
for (const [page, view, name] of nvFound) {
  if (!view) continue;
  await page.click(`#browser [data-act="stackview"]:has(span:text-is(${JSON.stringify(name)}))`);
  await page.waitForFunction((v) => window.spare.openView === v, view);
}
