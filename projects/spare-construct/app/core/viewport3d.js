// The 3D viewport, loaded only when the view opens.

import { late } from './late.js';
import { entries, register } from './registry.js';
import { C } from './state.js';
import { propertiesPalette } from './plan.js';

// The model closing takes its elements out of the 3D view's store, if the view was ever opened.
register.models({ id: 'view3d', order: 90, forget: () => C.three?.forget() });

// --- The 3D viewport: three.js, loaded only when this view opens ---

function threeD() {
  const screen = $('#sc-3d');
  if (screen.dataset.stack !== 'yes') {
    screen.dataset.stack = 'yes';
    screen.innerHTML = `<div class="center"><div class="canvas" id="iso-canvas"></div></div><aside class="side" id="iso-side" aria-label="Properties"></aside>`;
    startThree();
  }
  $('#hint').textContent = 'Drag to turn the view.';
  $('#iso-side').innerHTML = propertiesPalette();
  if (C.three) C.three.update();
}

async function startThree() {
  const THREE = await import('three');
  const { OrbitControls } = await import('three/addons/controls/OrbitControls.js');
  const { elementMeshes } = await import('/view3d.js');
  const { measure } = await import('./view3d/measure.js');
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
      }
      renderer.render(scene, camera);
    });
  };
  controls.addEventListener('change', draw);
  C.three = {
    update() {
      stale = true;
      draw();
    },
    // The model closed: what each feeder put in the store is taken out.
    forget() {
      for (const feeder of entries('feeders3d')) feeder.forget?.(meshes.store);
      stale = false;
      draw();
    },
    store: meshes.store,
    // What is held and what the last change wrote (core/view3d/measure.js), and how often the
    // store was fed: the two-browser test reads it.
    stats: () => ({ ...measure(meshes.store, renderer), feeds }),
  };
  C.three.update();
}

export { threeD };
