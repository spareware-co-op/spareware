// The 3D viewport, loaded only when the view opens.

import { late } from './late.js';
import { entries, register } from './registry.js';
import { C } from './state.js';
import { propertiesPalette } from './plan.js';

// The model closing takes its elements out of the 3D view's store, if the view was ever opened.
register.models({ id: 'view3d', order: 90, forget: () => C.three?.forget() });

// How the view is worked (construct-standard 01-the-page.md sections 2 and 4): the left button chooses
// (core/view3d/pick.js), so the view turns with Shift and the middle button, or the right button. The
// status bar says it whenever the view is shown (the page's own words for each screen, `HINTS`).
const HOW = 'Click an element to choose it, or drag a box. The middle button pans, and with Shift turns the view, as the right button does; the wheel zooms.';
HINTS['3d'] = HOW;

// --- The 3D viewport: three.js, loaded only when this view opens ---

function threeD() {
  const screen = $('#sc-3d');
  if (screen.dataset.stack !== 'yes') {
    screen.dataset.stack = 'yes';
    screen.innerHTML = `<div class="center"><div class="canvas" id="iso-canvas"></div></div><aside class="side" id="iso-side" aria-label="Properties"></aside>`;
    startThree();
  }
  $('#hint').textContent = HOW;
  $('#iso-side').innerHTML = propertiesPalette();
  if (C.three) C.three.update();
}

async function startThree() {
  const THREE = await import('three');
  const { OrbitControls } = await import('three/addons/controls/OrbitControls.js');
  const { elementMeshes } = await import('/view3d.js');
  const { measure } = await import('./view3d/measure.js');
  const { watchPicks } = await import('./view3d/pick.js');
  await import('./view3d/index.js'); // the 3D view's own files (their feeders register themselves)
  const box = $('#iso-canvas');
  const tokens = getComputedStyle(document.documentElement);
  const colour = (name) => new THREE.Color(tokens.getPropertyValue(name).trim());
  const scene = new THREE.Scene();
  scene.background = colour('--panel');
  scene.add(new THREE.AmbientLight(0xffffff, 1.6));
  const sun = new THREE.DirectionalLight(0xffffff, 1.6);
  sun.position.set(1, 3, 2);
  scene.add(sun);
  const camera = new THREE.PerspectiveCamera(45, box.clientWidth / box.clientHeight, 100, 500000);
  camera.position.set(-6000, 14000, 20000);
  const renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setSize(box.clientWidth, box.clientHeight);
  box.append(renderer.domElement);
  const controls = new OrbitControls(camera, renderer.domElement);
  controls.target.set(6000, 0, 4000);
  // The left button chooses (pick.js); the middle pans, and with Shift turns (the controls turn for a
  // button that pans when Shift is held); the right turns.
  controls.mouseButtons = { LEFT: null, MIDDLE: THREE.MOUSE.PAN, RIGHT: THREE.MOUSE.ROTATE };
  // Once the person turns or zooms the view it is theirs: the view then fits the model only when they
  // press "Fit the model", never by itself (as the model's cells and shapes arrive).
  let handled = false;
  controls.addEventListener('start', () => {
    handled = true;
  });
  // The camera turns to the target only in update(): with no loop to call it, it is called here, so
  // the first picture looks at the model as every later one does.
  controls.update();
  // How the triangles are drawn (each face's direction worked out by the card, both sides) is the
  // store's to say (core/view3d/mesh.js), and it sets it on each paint it uses.
  const paint = (name) => new THREE.MeshLambertMaterial({ color: colour(name) });
  const paints = { wall: paint('--ink-3'), door: paint('--app'), other: paint('--sink') };
  // A part of a shape (a layer of a wall) in its material's colour seen in projection, one paint
  // per colour; a material the server doesn't list takes its element's paint.
  const byColour = new Map();
  const partPaint = (material) => {
    const colour = late.colourOf(material, 'surface');
    if (!colour) return null;
    if (!byColour.has(colour)) {
      byColour.set(colour, new THREE.MeshLambertMaterial({ color: new THREE.Color(colour) }));
    }
    return byColour.get(colour);
  };
  const meshes = elementMeshes(THREE, paints, partPaint);
  scene.add(meshes.group);
  // What each step before a frame is handed (the registry's `steps3d`).
  const frame = { camera, store: meshes.store };
  // Drawn when something changed (the model, or the view turned), at most once a frame, and only
  // while the view is on screen: never in a loop. A loop drew every frame for as long as the page
  // was open, the 3D view shown or not, and a frame opened in this page (Workshop) shares its
  // main thread: with the drawing done in software, as a browser without a graphics processor does
  // it, the loop held that thread for seconds at a time.
  // What changed in the model is fed to the store in that same frame, and only if the view is shown:
  // while it is hidden a change is only noted (`stale`), and the one frame that shows the view feeds
  // every change since. The store writes only what differs (core/view3d/store.js).
  const shown = () => renderer.domElement.isConnected && renderer.domElement.offsetParent !== null;
  let asked = false;
  let stale = false;
  let feeds = 0;
  let frames = 0;
  // Near and far planes from what the store holds and how far the camera is from it: nothing is nearer
  // than the camera's distance less the model's radius, and nothing further than its distance and radius
  // (so a whole airport is not cut off at 500 m, and a person next to one wall still sees it).
  const FAR = 500000; // mm: as far as the view always saw
  const reach = new THREE.Sphere();
  const clip = () => {
    const held = meshes.store.extent();
    let near = 100;
    let far = FAR;
    if (held) {
      new THREE.Box3(
        new THREE.Vector3(held.min[0], held.min[2], held.min[1]),
        new THREE.Vector3(held.max[0], held.max[2], held.max[1]),
      ).getBoundingSphere(reach);
      const away = camera.position.distanceTo(reach.center);
      near = Math.max(near, (away - reach.radius) * 0.4);
      far = Math.max(FAR, (away + reach.radius) * 1.05);
    }
    if (camera.near !== near || camera.far !== far) {
      camera.near = near;
      camera.far = far;
      camera.updateProjectionMatrix();
    }
  };
  // The camera looks at `box` (model mm, z up) from the corner the first picture always looked from.
  const lookAt = (box) => {
    const sphere = new THREE.Box3(
      new THREE.Vector3(box.min[0], box.min[2], box.min[1]),
      new THREE.Vector3(box.max[0], box.max[2], box.max[1]),
    ).getBoundingSphere(new THREE.Sphere());
    const half = THREE.MathUtils.degToRad(Math.min(camera.fov, camera.fov * camera.aspect) / 2);
    const away = (Math.max(sphere.radius, 500) / Math.sin(half)) * 1.05;
    controls.target.copy(sphere.center);
    camera.position.copy(sphere.center).addScaledVector(new THREE.Vector3(-0.35, 0.55, 0.76).normalize(), away);
    controls.update();
    draw();
  };
  // What could not be loaded, in words, over the view: each feeder may say (`notice()`); nothing shown when none does.
  const notice = document.createElement('p');
  notice.id = 'iso-notice';
  notice.setAttribute('role', 'status');
  notice.hidden = true;
  notice.style.cssText =
    'position:absolute;left:8px;right:8px;bottom:8px;z-index:2;margin:0;padding:6px 10px;font-size:12px;background:var(--panel);color:var(--ink);border:1px solid var(--rule)';
  box.append(notice);
  const showNotice = () => {
    const words = entries('feeders3d')
      .map((feeder) => feeder.notice?.())
      .filter(Boolean)
      .join(' ');
    notice.textContent = words;
    notice.hidden = words === '';
  };
  const draw = () => {
    if (asked) return;
    asked = true;
    requestAnimationFrame(() => {
      asked = false;
      if (!shown()) return;
      if (stale) {
        stale = false;
        feeds += 1;
        try {
          for (const feeder of entries('feeders3d')) feeder.feed(meshes.store);
        } catch (error) {
          // A feeder that fails must not lose the change: it stays noted, so the next frame tries
          // again (no frame is asked for here, so a feeder that always fails does not loop).
          stale = true;
          console.error(`The 3D view could not take the model's changes: ${error}`);
        }
        showNotice();
      }
      clip();
      // The steps (core/view3d/steps/), in order: what the camera cannot see is left out of the draw.
      // One that fails leaves nothing out, so the frame is still drawn whole.
      try {
        for (const step of entries('steps3d')) step.step(frame);
      } catch (error) {
        meshes.store.cull(null);
        console.error(`The 3D view could not leave out what the camera cannot see: ${error}`);
      }
      renderer.render(scene, camera);
      frames += 1;
    });
  };
  controls.addEventListener('change', draw);
  // The view's box changes size when the views are tiled or put back as tabs (core/windows.js), or the
  // window does: the camera and the picture take the new size, and the view is drawn again.
  if (typeof ResizeObserver === 'function') {
    new ResizeObserver(() => {
      const [width, height] = [box.clientWidth, box.clientHeight];
      if (!(width > 0 && height > 0)) return;
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
      renderer.setSize(width, height);
      draw();
    }).observe(box);
  }
  // Leaving the 3D view (its screen is hidden, so the canvas no longer shows) stops what the feeders
  // are fetching; showing it again lets them carry on, and asks only for a draw: it notes no change.
  // A change noted while the view was hidden is fed by the frame that shows it (as is the one the
  // screen notes as it opens, `threeD()`); noting one here fed the whole store again a frame later.
  if (typeof IntersectionObserver === 'function') {
    new IntersectionObserver((seen) => {
      if (seen.length === 0) return;
      const here = shown(); // the same test the frame makes: the screen is on show or it is not
      for (const feeder of entries('feeders3d')) feeder[here ? 'resume' : 'pause']?.();
      if (here) draw();
    }).observe(renderer.domElement);
  }
  C.three = {
    update() {
      stale = true;
      draw();
    },
    // The model closed: what each feeder put in the store is taken out.
    forget() {
      for (const feeder of entries('feeders3d')) feeder.forget?.(meshes.store);
      stale = false;
      showNotice();
      draw();
    },
    store: meshes.store,
    camera,
    // The camera at the model: `fit()` at what the store holds, `fitTo(box)` at a box (model mm,
    // z up) such as the model's cells before its shapes have come. Either does nothing once the
    // person has turned the view, unless `force` is true (the button).
    fit(force = false) {
      const held = meshes.store.extent();
      if (held && (force || !handled)) lookAt(held);
    },
    fitTo(box, force = false) {
      if (force || !handled) lookAt(box);
    },
    // What is held and what the last change wrote (core/view3d/measure.js), how often the store was
    // fed and the view drawn, whether the view is on screen (`shown`) and a change waits for a frame
    // to feed it (`noted`), and what each feeder says of itself: the two-browser test reads it.
    stats: () => ({
      ...measure(meshes.store, renderer),
      feeds,
      frames,
      shown: shown(),
      noted: stale,
      feeders: Object.fromEntries(entries('feeders3d').map((feeder) => [feeder.id, feeder.stats?.() ?? null])),
    }),
  };
  // Choosing in the view: a click, a box, Tab, and what is chosen and lit drawn in their colours.
  watchPicks({ THREE, camera, canvas: renderer.domElement, box, store: meshes.store, draw });
  const fitButton = document.createElement('button');
  fitButton.type = 'button';
  fitButton.id = 'iso-fit';
  fitButton.className = 'btn';
  fitButton.style.cssText = 'position:absolute;top:8px;left:8px;z-index:2';
  fitButton.textContent = 'Fit the model';
  fitButton.addEventListener('click', () => {
    C.three.fit(true);
    handled = false;
  });
  box.append(fitButton);
  C.three.update();
}

export { threeD };
