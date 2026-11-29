/* Spare Construct · Workshop: the 3D view, drawn with three.js 0.170.0 (MIT, served from design/vendor), the same version
   the Spare Construct app loads. It only draws: each body's triangles, normals and edges come from the geometry kernel's
   builder (construct-workshop's mesh, in millimetres, where the body is), and three.js puts them on the screen with the
   camera, the lights and the picking. A body with no triangles (the prototype's builder makes none) is not drawn. */

import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';

const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim() || '#999999';

/* The triangles of a body, as three.js takes them. */
function geometryOf(mesh) {
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(mesh.positions, 3));
  g.setAttribute('normal', new THREE.Float32BufferAttribute(mesh.normals, 3));
  g.setIndex(new THREE.Uint32BufferAttribute(mesh.triangles, 1));
  return g;
}
const edgesOf = (mesh) => {
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.Float32BufferAttribute(mesh.edges, 3));
  return g;
};
/* An instance's pose: the kernel's map, 3 rows of 4. */
const matrixOf = (m) => new THREE.Matrix4().set(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11], 0, 0, 0, 1);

export function createView(host, { onPick } = {}) {
  const renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  host.appendChild(renderer.domElement);
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(css('--panel'));
  const camera = new THREE.PerspectiveCamera(35, 1, 1, 100000);
  camera.up.set(0, 0, 1);
  camera.position.set(260, -320, 220);
  const controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = false;
  controls.addEventListener('change', () => draw());
  scene.add(new THREE.HemisphereLight(0xffffff, 0xd8d4cc, 2.2));
  const sun = new THREE.DirectionalLight(0xffffff, 1.6);
  sun.position.set(300, -200, 500);
  scene.add(sun);
  const grid = new THREE.GridHelper(400, 40, css('--rule'), css('--hairline'));
  grid.rotateX(Math.PI / 2);
  scene.add(grid);
  const group = new THREE.Group();
  scene.add(group);
  let last = null, picks = [];

  function size() {
    const w = Math.max(1, host.clientWidth), h = Math.max(1, host.clientHeight);
    renderer.setSize(w, h, false);
    renderer.domElement.style.width = w + 'px';
    renderer.domElement.style.height = h + 'px';
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
    draw();
  }
  function draw() { renderer.render(scene, camera); }
  new ResizeObserver(size).observe(host);

  /* items: [{ body, at (the instance's map, for an assembly), tone, key }]. Gives how many bodies had no triangles. */
  function show(items, { fit = false } = {}) {
    for (const o of [...group.children]) { group.remove(o); o.geometry && o.geometry.dispose(); }
    picks = [];
    let missing = 0;
    const tones = { body: css('--sink'), sel: css('--app'), a: css('--sink'), b: css('--app-tint'), c: css('--panel-alt'), ghost: css('--hairline') };
    const edge = new THREE.LineBasicMaterial({ color: css('--ink') });
    for (const it of items) {
      const mesh3 = it.body.mesh;
      if (!mesh3 || !mesh3.triangles || !mesh3.triangles.length) { missing += 1; continue; }
      const m = it.at ? matrixOf(it.at) : new THREE.Matrix4();
      const mat = new THREE.MeshStandardMaterial({ color: tones[it.tone] || tones.body, roughness: 0.75, metalness: 0.05,
        transparent: it.tone === 'ghost', opacity: it.tone === 'ghost' ? 0.35 : 1, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
      const mesh = new THREE.Mesh(geometryOf(mesh3), mat);
      mesh.matrixAutoUpdate = false;
      mesh.matrix.copy(m);
      mesh.userData = { key: it.key };
      group.add(mesh);
      picks.push(mesh);
      const lines = new THREE.LineSegments(edgesOf(mesh3), edge);
      lines.matrixAutoUpdate = false;
      lines.matrix.copy(m);
      group.add(lines);
    }
    group.updateMatrixWorld(true);
    if (fit || !last) look('iso');
    last = items;
    draw();
    return missing;
  }

  function bounds() {
    const box = new THREE.Box3();
    for (const o of picks) box.expandByObject(o);
    if (box.isEmpty()) box.set(new THREE.Vector3(-50, -50, 0), new THREE.Vector3(50, 50, 50));
    return box;
  }
  /* iso, front (looking along +y), top, right (looking along -x) */
  function look(side) {
    const box = bounds(), c = box.getCenter(new THREE.Vector3()), r = Math.max(30, box.getSize(new THREE.Vector3()).length() * 0.62);
    const dir = { iso: [0.62, -0.78, 0.5], front: [0, -1, 0.0001], top: [0, -0.0001, 1], right: [1, 0, 0.0001] }[side] || [0.62, -0.78, 0.5];
    const d = new THREE.Vector3(...dir).normalize().multiplyScalar(r / Math.tan((camera.fov * Math.PI) / 360));
    camera.position.copy(c).add(d);
    controls.target.copy(c);
    controls.update();
    draw();
  }

  const ray = new THREE.Raycaster();
  let down = null;
  renderer.domElement.addEventListener('pointerdown', (e) => { down = [e.clientX, e.clientY]; });
  renderer.domElement.addEventListener('pointerup', (e) => {
    if (!down || Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
    const r = renderer.domElement.getBoundingClientRect();
    ray.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1), camera);
    const hit = ray.intersectObjects(picks, false)[0];
    if (onPick) onPick(hit ? hit.object.userData.key : null);
  });

  size();
  return { show, look, draw, canvas: renderer.domElement };
}
