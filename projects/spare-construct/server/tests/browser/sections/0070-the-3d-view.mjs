console.log('\n   The 3D view');
// Covers: app/core/view3d/ app/core/viewport3d.js app/view3d.js server/src/scene_cells.rs
//   server/src/scene_display.rs server/src/scene_displays.rs server/src/scene_occupied.rs app/core/shapes.js
//   crates/construct-shapes/ crates/construct-wasm/ app/pkg/ server/src/shapes.rs server/src/geometry.rs
//   crates/construct-regen/src/regenerator.rs crates/construct-regen/src/kernel.rs
//   crates/construct-regen/src/kernel/ crates/construct-regen/src/stand_in.rs server/shapes-kernel/
await anna.click('#browser [data-act="go"][data-a="3d"]');
await anna.waitForSelector('#iso-canvas canvas');
await anna.waitForTimeout(500);
await shot(anna, 'anna-3d');
pass('the shapes draw in 3D');

// The first picture faces the model: before any drag, the middle of what is drawn is near the
// middle of the view (the camera turns to the orbit's target only when told to, and a first picture
// once looked at the model's corner, the model off to one side). The canvas as Anna's screen shows
// it is read back in her page: the extent of everything that is not the view's background, apart
// from the canvas's edge (a pixel or two of its neighbours) and the toast, which shows for a few
// seconds over its foot.
const drawnExtent = async () => {
  await anna.waitForFunction(() => document.getElementById('toast')?.hidden !== false, null, { timeout: 15000 });
  const png = (await anna.locator('#iso-canvas canvas').screenshot()).toString('base64');
  return anna.evaluate(async (data) => {
    const image = new Image();
    image.src = `data:image/png;base64,${data}`;
    await image.decode();
    const flat = document.createElement('canvas');
    flat.width = image.width;
    flat.height = image.height;
    const context = flat.getContext('2d');
    context.drawImage(image, 0, 0);
    const { data: pixels } = context.getImageData(0, 0, flat.width, flat.height);
    const edge = 4;
    const ref = (edge * flat.width + edge) * 4; // the view's background, inside its edge
    const apart = (i) => Math.abs(pixels[i] - pixels[ref]) + Math.abs(pixels[i + 1] - pixels[ref + 1]) + Math.abs(pixels[i + 2] - pixels[ref + 2]) > 24;
    const found = { left: flat.width, right: -1, top: flat.height, bottom: -1, background: [pixels[ref], pixels[ref + 1], pixels[ref + 2]].join(',') };
    for (let y = edge; y < flat.height - edge; y += 1) {
      for (let x = edge; x < flat.width - edge; x += 1) {
        if (!apart((y * flat.width + x) * 4)) continue;
        found.left = Math.min(found.left, x);
        found.right = Math.max(found.right, x);
        found.top = Math.min(found.top, y);
        found.bottom = Math.max(found.bottom, y);
      }
    }
    return { width: flat.width, height: flat.height, ...found };
  }, png);
};
let firstPicture = await drawnExtent();
for (let tries = 0; tries < 50 && firstPicture.right < 0; tries += 1) {
  await anna.waitForTimeout(200);
  firstPicture = await drawnExtent();
}
const pictureMiddle = {
  x: (firstPicture.left + firstPicture.right) / 2 / firstPicture.width,
  y: (firstPicture.top + firstPicture.bottom) / 2 / firstPicture.height,
};
check(
  firstPicture.right >= 0 && Math.abs(pictureMiddle.x - 0.5) < 0.15 && Math.abs(pictureMiddle.y - 0.5) < 0.15,
  `the first 3D picture faces the model: what is drawn has its middle at ${(pictureMiddle.x * 100).toFixed(0)}% across and ${(pictureMiddle.y * 100).toFixed(0)}% down the view, within 15% of the middle (it spans x ${firstPicture.left} to ${firstPicture.right} of ${firstPicture.width}, y ${firstPicture.top} to ${firstPicture.bottom} of ${firstPicture.height}, against ${firstPicture.background})`,
);

// The 3D view keeps what is on the card and writes only what changed (piece A116, the scene store in
// app/core/view3d/store.js). It holds the elements the plan holds, an update with nothing changed
// writes nothing, and nothing is fed to it while the view is hidden: a change made then is applied
// by the one frame that shows the view again.
const held3d = await anna.evaluate(() => window.spare.three.stats());
check(
  held3d.elements > 0 && held3d.batches > 0 && held3d.instances >= held3d.elements && held3d.drawn.calls > 0,
  `the 3D view holds ${held3d.elements} elements as ${held3d.instances} slots in ${held3d.batches} batches, and drew ${held3d.drawn.calls} calls`,
);
await anna.evaluate(() => window.spare.three.update());
await anna.waitForFunction(
  (feeds) => {
    const now = window.spare.three.stats();
    return now.feeds > feeds && now.last.elements === 0 && now.last.matrices === 0 && now.last.instancesAdded === 0;
  },
  held3d.feeds,
);
pass('an update with nothing changed writes nothing to the 3D view');
const aFrame = () => anna.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
// A wait on the 3D view that, when it times out, says what the view then held: how often it fed the
// store and drew, whether it was shown and a change was noted, and the model feeder's own figures.
const view3dWait = async (what, ok, arg) => {
  try {
    await anna.waitForFunction(ok, arg);
  } catch (error) {
    const then = await anna.evaluate(() => {
      const { feeds, frames, shown, noted, feeders } = window.spare.three.stats();
      return { feeds, frames, shown, noted, model: feeders.model };
    });
    throw new Error(`FAILED: ${what}: ${error.message.split('\n')[0]}; waited with ${JSON.stringify(arg)}, the 3D view then ${JSON.stringify(then)}`);
  }
};
// Other parts of the page ask the 3D view for frames too (the model feeder asks at most every 250 ms
// while the model arrives), and a count of feeds waited for after the fact may already have been passed
// (issue #1480: a second feed came between reading the count and the failing frame, so the wait for one
// more matched it, and the wait for two more never matched). So each frame's feed is read in the page as
// that frame runs: `watchFeeds(n, fail)` notes the next `n` frames that feed the store, each when its
// first feeder (the level feeder) hands the store what it holds: the view's counts then (`during`),
// whether the store took it (`fed`), and the counts once the frame is over (`after`, read in a microtask,
// which runs before any other task can ask the view for anything). With `fail` the first of them fails:
// that feeder throws instead. `window.__feedsStop()` stops the watch before `n` frames have fed.
const watchFeeds = (count, fail = false) =>
  anna.evaluate(
    ({ count, fail }) => {
      const three = window.spare.three;
      const { store } = three;
      const real = store.sync;
      const counts = () => {
        const { feeds, frames, noted } = three.stats();
        return { feeds, frames, noted };
      };
      const seen = (window.__feedsSeen = []);
      const watching = (...args) => {
        const frame = { during: counts(), fed: false, after: null };
        seen.push(frame);
        queueMicrotask(() => {
          frame.after = counts();
        });
        if (seen.length === count) store.sync = real;
        if (fail && seen.length === 1) throw new Error('a feeder failing once');
        const done = real.apply(store, args);
        frame.fed = true;
        return done;
      };
      store.sync = watching;
      window.__feedsStop = () => {
        if (store.sync === watching) store.sync = real;
      };
    },
    { count, fail },
  );
// The frames `watchFeeds` noted, once the `count`th is over.
const feedsSeen = async (count, what) => {
  await view3dWait(what, (n) => window.__feedsSeen.length >= n && window.__feedsSeen[n - 1].after !== null, count);
  return anna.evaluate(() => window.__feedsSeen);
};
// The model has all come before the view is left, so the model feeder asks nothing more of it: its
// last ask comes at most 250 ms after the model's last answer, and the plan is shown and a frame waited
// for before the view is shown again.
await view3dWait('the model has all come before the 3D view is left', () => window.spare.three.stats().feeders.model?.settled !== false);
await anna.click('#browser [data-act="view"][data-a="l1"]');
await anna.waitForSelector('#pv-canvas');
const fedBefore = (await anna.evaluate(() => window.spare.three.stats())).feeds;
await anna.evaluate(() => window.spare.three.update());
await aFrame();
const hidden3d = await anna.evaluate(() => {
  const { feeds, frames, noted } = window.spare.three.stats();
  return { feeds, frames, noted };
});
check(hidden3d.feeds === fedBefore && hidden3d.noted, 'while the plan is shown, a change asked of the 3D view is only noted: the store is not fed');
// Nothing feeds while the view is hidden, so the first feed watched is on a frame that shows it: the first
// frame drawn, it feeds the store and the store takes it, and once that frame is over it has fed once.
// A second feed is watched for too: the frames drawn after it must not feed again.
await watchFeeds(2);
await anna.click('#browser [data-act="go"][data-a="3d"]');
const [shownAgain] = await feedsSeen(1, 'the frame that shows the 3D view again feeds it');
check(
  shownAgain.during.frames === hidden3d.frames &&
    shownAgain.during.feeds === hidden3d.feeds + 1 &&
    shownAgain.fed &&
    shownAgain.after.feeds === hidden3d.feeds + 1,
  `and the frame that shows the 3D view again feeds it once: the first frame drawn feeds the store, once (${JSON.stringify({ hidden: hidden3d, shown: shownAgain })})`,
);
// Showing the view noted nothing more than the change made while it was hidden, so the frames drawn after
// the showing one feed nothing (issue #1496: the view's own observer of the canvas noted a change when the
// view came on screen, and the next frame fed the whole store again). A few frames go by, then the view is
// turned three times, each turn a frame drawn, and the store has still been fed once.
await aFrame();
await anna.locator('#iso-canvas canvas').hover();
for (let turn = 0; turn < 3; turn += 1) {
  const drawn = (await anna.evaluate(() => window.spare.three.stats())).frames;
  await anna.mouse.wheel(0, 40);
  await view3dWait('a turn of the 3D view draws a frame', (before) => window.spare.three.stats().frames > before, drawn);
}
const afterShown = await anna.evaluate(() => {
  window.__feedsStop();
  const { feeds, frames, noted } = window.spare.three.stats();
  return { feeds, frames, noted, fedOn: window.__feedsSeen.map((frame) => frame.during.frames) };
});
check(
  afterShown.fedOn.length === 1 && afterShown.feeds === hidden3d.feeds + 1 && afterShown.frames >= shownAgain.after.frames + 3 && !afterShown.noted,
  `and no frame after it feeds again: ${afterShown.frames - shownAgain.after.frames} frames drawn since, the store fed on ${afterShown.fedOn.length} frame(s) in all (${JSON.stringify({ hidden: hidden3d, shown: shownAgain, since: afterShown })})`,
);
// A feeder that fails once does not lose the change: once that frame is over the change is still noted,
// and the next frame the view draws feeds it (here a turn of the view asks for that frame without noting
// anything new, unless another part of the page asks first).
await watchFeeds(2, true);
await anna.evaluate(() => window.spare.three.update());
const [failing] = await feedsSeen(1, 'the frame whose feeder fails');
check(failing.after.noted, `a feeder that fails once leaves the change noted (${JSON.stringify(failing)})`);
await anna.locator('#iso-canvas canvas').hover();
await anna.mouse.wheel(0, 40);
const [, nextFeed] = await feedsSeen(2, 'the next frame feeds the change');
// The very next frame drawn feeds it, the store takes it, and once that frame is over nothing is noted.
check(
  nextFeed.during.frames === failing.after.frames &&
    nextFeed.during.feeds === failing.after.feeds + 1 &&
    nextFeed.fed &&
    !nextFeed.after.noted,
  `and the next frame feeds it (${JSON.stringify({ failing, next: nextFeed })})`,
);
// The store's own checks (storeChecks, below: what it writes for a move, a new shape, a dropped
// element, growing, packing and a far origin), run in Anna's page against its own three.js and view3d.js.
const storeResults = await anna.evaluate(
  `(async () => { const THREE = await import('three'); const { elementMeshes } = await import('/view3d.js'); return (${storeChecks.toString()})(THREE, elementMeshes); })()`,
);
check(storeResults.length > 20, `the 3D store's own checks ran in the page (${storeResults.length} of them)`);
for (const { ok, label } of storeResults) check(ok, `the 3D store: ${label}`);
// The pictures (pictureChecks, above): the view's pixels against a reference view that holds an item for
// every part, drawn from the same camera in a canvas of its own: none may differ (with the sort on, none outside ties).
const pictureResults = await anna.evaluate(
  `(async () => { const THREE = await import('three'); const { elementMeshes } = await import('/view3d.js'); const { compare } = await import('/core/view3d/compare.js'); return (${pictureChecks.toString()})(THREE, elementMeshes, compare); })()`,
);
check(pictureResults.length === 30, `the 3D view's picture checks ran in the page (${pictureResults.length} of them)`);
for (const { ok, label } of pictureResults) check(ok, `the 3D picture: ${label}`);

