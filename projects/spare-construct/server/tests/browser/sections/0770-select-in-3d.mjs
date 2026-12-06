console.log('\n   Select in 3D');
// Covers: app/core/view3d/pick.js app/core/view3d/chosen.js app/core/view3d/store.js app/core/view3d/index.js app/core/viewport3d.js app/core/selection.js
//   app/core/viewport3d.js app/core/selection.js app/core/parameters.js app/core/frame.js
//   crates/construct-api/src/cloud/deleting.rs
// Anna opens the 3D view and turns it on the select deck (the sections before) until the picture
// holds nothing of the model but the deck's walls and, over them, the wall on the level above
// the deck (W-sg), which her plan does not draw. The pointer over a wall lights it, and once it rests
// the status bar and a tooltip name it by its category and type. A click chooses a wall, drawn in the
// selection's colour, and the palette beside the view shows it; Ctrl and a click adds a second, Shift
// and a click takes the first away, and a click on nothing lets go. A box drawn left to right round
// two walls (a window) chooses both; a window over half a wall chooses nothing, and the same box drawn
// right to left (a crossing) chooses it; a crossing in an empty corner of the slanted wall's boxes
// chooses nothing, and one on the wall chooses it; with Ctrl a box adds, with Shift it takes away.
// Over the chain's middle wall Tab offers the chain, named in the status bar, and a click chooses all
// three; Esc lets go. Two walls chosen in 3D are marked in her plan too, and Delete in the 3D view
// deletes both in one entry; one undo brings them back. The wall over the deck chosen in 3D shows its
// category and type in the palette, and the palette's Delete deletes it by its own kind's command; one
// undo brings it back. Last, a drag with the left button never turns the view, and one with Shift and
// the middle button does.
const s3Deck = ['W-sa', 'W-sb', 'W-sc', 'W-sd', 'W-se', 'W-sf'];
const s3Mine = [...s3Deck, smAway];
// Anna's 3D view as its store holds it now, read from the store's slots with the library's own
// projection and rays: for each of `ids`, the rectangle its boxes make on the screen (`front`: every
// corner of them in front of the camera) and the point nearest its middle where a ray meets it first
// (`at`, or null); every other element whose boxes reach into `area` (by default the whole view; one
// partly behind the camera counts as reaching it); a point where a ray meets nothing (`empty`); what
// rays meet over `probe`, a rectangle read every 2 pixels (`hits`); and what is drawn in a colour of its
// own (`tinted`).
const s3Look = (ids, area = null, probe = null) =>
  anna.evaluate(
    async ([wanted, area, probe]) => {
      const THREE = await import('three');
      const { camera, store } = window.spare.three;
      const rect = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
      camera.updateMatrixWorld();
      store.group.updateMatrixWorld(true);
      const owners = new Map();
      for (const id of store.ids()) for (const slot of store.slots(id)) owners.set(`${slot.mesh.uuid} ${slot.instance}`, id);
      const box = new THREE.Box3();
      const place = new THREE.Matrix4();
      const boundsOf = (id) => {
        const r = { left: Infinity, right: -Infinity, top: Infinity, bottom: -Infinity, front: true, behind: true };
        for (const slot of store.slots(id)) {
          slot.mesh.getBoundingBoxAt(slot.geometry, box);
          slot.mesh.getMatrixAt(slot.instance, place).premultiply(slot.mesh.matrixWorld);
          for (let k = 0; k < 8; k += 1) {
            const p = new THREE.Vector3(k & 1 ? box.max.x : box.min.x, k & 2 ? box.max.y : box.min.y, k & 4 ? box.max.z : box.min.z).applyMatrix4(place);
            const inFront = p.clone().applyMatrix4(camera.matrixWorldInverse).z <= -camera.near;
            r.front &&= inFront;
            r.behind &&= !inFront;
            p.project(camera);
            const [x, y] = [rect.left + ((p.x + 1) / 2) * rect.width, rect.top + ((1 - p.y) / 2) * rect.height];
            r.left = Math.min(r.left, x);
            r.right = Math.max(r.right, x);
            r.top = Math.min(r.top, y);
            r.bottom = Math.max(r.bottom, y);
          }
        }
        return r;
      };
      const raycaster = new THREE.Raycaster();
      const firstAt = (x, y) => {
        raycaster.setFromCamera(new THREE.Vector2(((x - rect.left) / rect.width) * 2 - 1, 1 - ((y - rect.top) / rect.height) * 2), camera);
        const hit = raycaster.intersectObjects(store.group.children, false).find((one) => one.object.visible);
        return hit ? (owners.get(`${hit.object.uuid} ${hit.batchId}`) ?? '?') : null;
      };
      // Clear of the view's edges, its "Fit the model" button (top left) and its notice (along its foot).
      const clear = (x, y) => x > rect.left + 120 && x < rect.right - 8 && y > rect.top + 48 && y < rect.bottom - 48;
      const found = {};
      for (const id of wanted) {
        const r = boundsOf(id);
        const [mx, my] = [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
        const tries = [];
        for (let i = 0; i <= 16; i += 1) for (let j = 0; j <= 16; j += 1) tries.push([r.left + ((r.right - r.left) * i) / 16, r.top + ((r.bottom - r.top) * j) / 16]);
        tries.sort((a, b) => Math.hypot(a[0] - mx, a[1] - my) - Math.hypot(b[0] - mx, b[1] - my));
        found[id] = { ...r, at: tries.find(([x, y]) => clear(x, y) && firstAt(x, y) === id) ?? null };
      }
      const reach = area ?? { left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom };
      const others = store.ids().filter((id) => {
        if (wanted.includes(id)) return false;
        const r = boundsOf(id);
        if (r.behind) return false;
        return !r.front || (r.left <= reach.right && r.right >= reach.left && r.top <= reach.bottom && r.bottom >= reach.top);
      });
      let empty = null;
      for (let i = 1; i < 20 && !empty; i += 1) {
        for (let j = 1; j < 20 && !empty; j += 1) {
          const [x, y] = [rect.left + (rect.width * i) / 20, rect.top + (rect.height * j) / 20];
          if (clear(x, y) && firstAt(x, y) === null) empty = [x, y];
        }
      }
      const hits = new Set();
      if (probe) for (let x = probe.left; x <= probe.right; x += 2) for (let y = probe.top; y <= probe.bottom; y += 2) hits.add(firstAt(x, y));
      hits.delete(null);
      return { found, others, empty, hits: [...hits], tinted: [...store.tinted()].sort() };
    },
    [ids, area, probe],
  );
const s3Grow = (r, by) => ({ left: r.left - by, right: r.right + by, top: r.top - by, bottom: r.bottom + by });
const s3Square = ([x, y], half) => ({ left: x - half, right: x + half, top: y - half, bottom: y + half });
const s3Meets = (a, b) => a.left <= b.right && a.right >= b.left && a.top <= b.bottom && a.bottom >= b.top;
// A click in the view at a point of the screen, with a key held (Control adds, Shift takes away) or none.
const s3Click = async ([x, y], key) => {
  if (key) await anna.keyboard.down(key);
  await anna.mouse.click(x, y);
  if (key) await anna.keyboard.up(key);
};
// A box dragged over the view round `area`: left to right (a window), or right to left (a crossing).
const s3Box = async (area, crossing, key) => {
  const [from, to] = crossing ? [[area.right, area.top], [area.left, area.bottom]] : [[area.left, area.top], [area.right, area.bottom]];
  const clear = await anna.evaluate(() => {
    const r = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
    return { left: r.left + 120, right: r.right - 8, top: r.top + 48, bottom: r.bottom - 48 };
  });
  if (!(area.left >= clear.left && area.right <= clear.right && area.top >= clear.top && area.bottom <= clear.bottom)) {
    throw new Error(`FAILED: a box ${JSON.stringify(area)} reaches past the clear part of the view ${JSON.stringify(clear)}`);
  }
  if (key) await anna.keyboard.down(key);
  await anna.mouse.move(...from);
  await anna.mouse.down();
  await anna.mouse.move((from[0] + to[0]) / 2, (from[1] + to[1]) / 2, { steps: 3 });
  await anna.mouse.move(...to, { steps: 3 });
  await anna.waitForSelector('#iso-canvas .sel-box:not([hidden])');
  await anna.mouse.up();
  if (key) await anna.keyboard.up(key);
};
// What the store draws in a colour of its own is `want` (ID to colour), and nothing else.
const s3WaitTint = async (want, what) => {
  const wanted = JSON.stringify(Object.entries(want).sort());
  await anna.waitForFunction((w) => JSON.stringify([...window.spare.three.store.tinted()].sort()) === w, wanted).catch(() => {});
  const got = JSON.stringify((await s3Look([])).tinted);
  check(got === wanted, `${what} (drawn in a colour of their own: ${got})`);
};
// The colour the view shows at a point of the screen, from a picture of it: [r, g, b].
const s3Pixel = async ([x, y]) => {
  await aFrame();
  const png = (await anna.locator('#iso-canvas canvas').screenshot()).toString('base64');
  return anna.evaluate(
    async ({ data, at }) => {
      const rect = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
      const image = new Image();
      image.src = `data:image/png;base64,${data}`;
      await image.decode();
      const flat = document.createElement('canvas');
      flat.width = image.width;
      flat.height = image.height;
      const context = flat.getContext('2d');
      context.drawImage(image, 0, 0);
      const px = Math.round(((at[0] - rect.left) / rect.width) * image.width);
      const py = Math.round(((at[1] - rect.top) / rect.height) * image.height);
      return [...context.getImageData(px, py, 1, 1).data.slice(0, 3)];
    },
    { data: png, at: [x, y] },
  );
};
const s3Apart = (a, b) => a.reduce((sum, v, i) => sum + Math.abs(v - b[i]), 0);
const s3Hint = () => anna.evaluate(() => document.querySelector('#hint')?.textContent ?? '');
const s3Words = (view) => [view.category?.name, view.type?.name].filter(Boolean).join(' : ');

await anna.keyboard.press('Escape');
await anna.evaluate(() => ACT.seltool());
await anna.click('#browser [data-act="go"][data-a="3d"]');
await anna.waitForSelector('#iso-canvas canvas');
await anna.waitForFunction(
  (ids) => {
    const three = window.spare.three;
    return Boolean(three?.stats().feeders.model?.settled) && ids.every((id) => three.store.has(id));
  },
  s3Mine,
  { timeout: 90000 },
);
pass("Anna's 3D view holds the deck's walls and the wall over the deck");
await anna.waitForFunction(() => S.screen === '3d' && S.tool === 'select');
// She turns the wheel over the view: it is hers now, so the feeders never fit it again by themselves.
await anna.locator('#iso-canvas canvas').hover();
await anna.mouse.wheel(0, -100);
// She turns the view until it holds the deck's walls and the wall over them and nothing else of the
// model. The deck is 50 m up, and earlier sections leave elements under it and round it, some tall,
// so she looks up at it from under it: from 18 m to 3 m below its walls, straight under their middle
// or up to 12 m to a side, each place looking at their middle. Each place is first judged by the
// elements' boxes alone (no other box reaches into the picture, and none is partly behind her); the
// first that passes, once she has turned there so her walls sit in the view's clear part, and from
// which they all lie inside that part and a ray reaches each of them first is the one she keeps. If
// none serves, the check names the places tried and the tallest things that stood in the way.
const s3Candidates = await anna.evaluate(
  async ([deck, mine]) => {
    const THREE = await import('three');
    const { camera, store } = window.spare.three;
    const rect = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
    store.group.updateMatrixWorld(true);
    const box = new THREE.Box3();
    const place = new THREE.Matrix4();
    const boxOf = (id) => {
      const all = new THREE.Box3();
      for (const slot of store.slots(id)) {
        slot.mesh.getBoundingBoxAt(slot.geometry, box);
        all.union(box.applyMatrix4(slot.mesh.getMatrixAt(slot.instance, place).premultiply(slot.mesh.matrixWorld)));
      }
      return all;
    };
    const walls = new THREE.Box3();
    for (const id of deck) walls.union(boxOf(id));
    const middle = walls.getCenter(new THREE.Vector3());
    const rest = store
      .ids()
      .filter((id) => !mine.includes(id))
      .map((id) => ({ id, b: boxOf(id) }))
      .filter((r) => !r.b.isEmpty());
    // Whether a box reaches into the picture, as the section's own look judges it: partly behind the
    // camera counts; wholly behind does not.
    const reaches = (b) => {
      let front = true;
      let behind = true;
      const r = { left: Infinity, right: -Infinity, top: Infinity, bottom: -Infinity };
      for (let k = 0; k < 8; k += 1) {
        const p = new THREE.Vector3(k & 1 ? b.max.x : b.min.x, k & 2 ? b.max.y : b.min.y, k & 4 ? b.max.z : b.min.z);
        const inFront = p.clone().applyMatrix4(camera.matrixWorldInverse).z <= -camera.near;
        front &&= inFront;
        behind &&= !inFront;
        p.project(camera);
        const [x, y] = [rect.left + ((p.x + 1) / 2) * rect.width, rect.top + ((1 - p.y) / 2) * rect.height];
        r.left = Math.min(r.left, x);
        r.right = Math.max(r.right, x);
        r.top = Math.min(r.top, y);
        r.bottom = Math.max(r.bottom, y);
      }
      if (behind) return false;
      return !front || (r.left <= rect.right && r.right >= rect.left && r.top <= rect.bottom && r.bottom >= rect.top);
    };
    const clean = [];
    const blockers = new Map();
    for (const under of [18000, 15000, 12000, 9000, 6000, 3000]) {
      for (const dx of [0, -6000, 6000, -12000, 12000]) {
        for (const dz of [0, -6000, 6000, -12000, 12000]) {
          const at = [middle.x + dx, walls.min.y - under, middle.z + dz - 600];
          camera.position.set(...at);
          camera.lookAt(middle);
          camera.updateMatrixWorld();
          window.spare.three.update();
          camera.updateMatrixWorld();
          const inWay = rest.filter((r) => reaches(r.b));
          if (inWay.length === 0) clean.push(at);
          for (const r of inWay) blockers.set(r.id, (blockers.get(r.id) ?? 0) + 1);
        }
      }
    }
    const tallest = [...blockers.keys()]
      .map((id) => rest.find((r) => r.id === id))
      .sort((a, b) => b.b.max.y - a.b.max.y)
      .slice(0, 6)
      .map((r) => `${r.id} x ${Math.round(r.b.min.x)}..${Math.round(r.b.max.x)} up ${Math.round(r.b.min.y)}..${Math.round(r.b.max.y)} z ${Math.round(r.b.min.z)}..${Math.round(r.b.max.z)}`);
    return { clean, tallest, middle: middle.toArray() };
  },
  [s3Deck, s3Mine],
);
const s3Put = (at, middle) =>
  anna.evaluate(
    ([at, middle]) => {
      const { camera } = window.spare.three;
      camera.position.set(...at);
      camera.lookAt(...middle);
      camera.updateMatrixWorld();
      window.spare.three.update();
    },
    [at, middle],
  );
// The part of the view clear of its edges and its controls, where the section's boxes are drawn
// (the same part s3Box keeps to), and the canvas it lies in.
const s3Parts = await anna.evaluate(() => {
  const r = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
  return { canvas: { left: r.left, right: r.right, top: r.top, bottom: r.bottom }, clear: { left: r.left + 120, right: r.right - 8, top: r.top + 48, bottom: r.bottom - 48 } };
});
// The rectangle the boxes of all her walls make on the screen, with the 8 pixels round them the
// section's boxes reach past them, and whether it lies inside the clear part.
const s3Union = (look) =>
  s3Grow(
    {
      left: Math.min(...s3Mine.map((id) => look.found[id].left)),
      right: Math.max(...s3Mine.map((id) => look.found[id].right)),
      top: Math.min(...s3Mine.map((id) => look.found[id].top)),
      bottom: Math.max(...s3Mine.map((id) => look.found[id].bottom)),
    },
    8,
  );
const s3Fits = (r) => r.left >= s3Parts.clear.left && r.right <= s3Parts.clear.right && r.top >= s3Parts.clear.top && r.bottom <= s3Parts.clear.bottom;
const s3Mid = (r) => [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
// From where she stands, the point to look at so that what is at `q` on the screen comes to the
// view's middle: on the ray through `q`, as far from her as the point she looks at now.
const s3AimThrough = (at, aim, q) =>
  anna.evaluate(
    async ([at, aim, q]) => {
      const THREE = await import('three');
      const { camera } = window.spare.three;
      const rect = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
      camera.updateMatrixWorld();
      const ray = new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(((q[0] - rect.left) / rect.width) * 2 - 1, 1 - ((q[1] - rect.top) / rect.height) * 2), camera);
      return ray.ray.at(new THREE.Vector3(...at).distanceTo(new THREE.Vector3(...aim)), new THREE.Vector3()).toArray();
    },
    [at, aim, q],
  );
// At each place she turns, without moving, until her walls sit in the middle of the clear part
// (the clear part is not the canvas's middle: the controls take more of its left), and keeps the
// place only if they then lie inside it.
let s3View = null;
const s3Tried = [];
for (const at of s3Candidates.clean) {
  let aim = s3Candidates.middle;
  await s3Put(at, aim);
  await aFrame();
  let look = await s3Look(s3Mine);
  for (let turn = 0; turn < 4 && !s3Fits(s3Union(look)); turn += 1) {
    const [ux, uy] = s3Mid(s3Union(look));
    const [cx, cy] = s3Mid(s3Parts.clear);
    const [mx, my] = s3Mid(s3Parts.canvas);
    aim = await s3AimThrough(at, aim, [mx + ux - cx, my + uy - cy]);
    await s3Put(at, aim);
    await aFrame();
    look = await s3Look(s3Mine);
  }
  const reached = s3Mine.every((id) => look.found[id].front && look.found[id].at);
  const fits = s3Fits(s3Union(look));
  s3Tried.push(
    `${at.map(Math.round).join(',')}: others ${look.others.join(' ') || 'none'}${reached ? '' : ', not every wall reached'}${fits ? '' : `, the walls reach past the clear part (${JSON.stringify(s3Union(look))})`}`,
  );
  if (look.others.length === 0 && reached && fits) {
    s3View = look;
    console.log(`      she looks up from ${at.map(Math.round).join(', ')} at ${aim.map(Math.round).join(', ')} (the walls' middle at ${s3Candidates.middle.map(Math.round).join(', ')})`);
    break;
  }
}
check(
  s3View !== null,
  `from one of the places under the deck, nothing else of the model is in the picture and her walls lie in its clear part (clean by boxes: ${s3Candidates.clean.length}; tried: ${s3Tried.join('; ') || 'none'}; in the way, tallest first: ${s3Candidates.tallest.join('; ')})`,
);
check(
  s3Mine.every((id) => s3View.found[id].front && s3View.found[id].at),
  `a ray of the view reaches each of the deck's walls and the wall over it first (${JSON.stringify(Object.fromEntries(s3Mine.map((id) => [id, s3View.found[id].at])))})`,
);
check(s3View.empty !== null, `and at ${JSON.stringify(s3View.empty)} it reaches nothing`);
const s3At = Object.fromEntries(s3Mine.map((id) => [id, s3View.found[id].at]));
const s3Colours = await anna.evaluate(async () => {
  const THREE = await import('three');
  const tokens = getComputedStyle(document.documentElement);
  return { chosen: new THREE.Color(tokens.getPropertyValue('--app-strong').trim()).getHex(), lit: new THREE.Color(tokens.getPropertyValue('--app').trim()).getHex() };
});

// The pointer over a wall lights it and, once it rests, names it.
await anna.mouse.move(...s3View.empty, { steps: 2 });
await s3WaitTint({}, 'over nothing, nothing is lit');
const s3Plain = await s3Pixel(s3At['W-sa']);
await anna.mouse.move(...s3At['W-sa'], { steps: 2 });
await s3WaitTint({ 'W-sa': s3Colours.lit }, 'the pointer over a wall lights it in the highlight colour');
const s3NameA = s3Words(await asAnna('parameters/W-sa'));
await anna.waitForFunction((w) => document.querySelector('#hint')?.textContent === w, s3NameA).catch(() => {});
check((await s3Hint()) === s3NameA, `once the pointer rests on it, the status bar names it (${await s3Hint()})`);
check((await anna.evaluate(() => document.querySelector('#iso-canvas')?.getAttribute('title'))) === s3NameA, 'and so does a tooltip over the view');

// Clicks: one, then Ctrl adds, Shift takes away, and a click on nothing lets go.
await s3Click(s3At['W-sa']);
await smWaitChosen(anna, ['W-sa'], 'a click in the 3D view chooses the wall');
await s3WaitTint({ 'W-sa': s3Colours.chosen }, 'the wall chosen is drawn in the selection colour');
await anna.mouse.move(...s3View.empty, { steps: 2 });
const s3Shown = await s3Pixel(s3At['W-sa']);
const s3ChosenRgb = [(s3Colours.chosen >> 16) & 255, (s3Colours.chosen >> 8) & 255, s3Colours.chosen & 255];
check(
  s3Apart(s3Plain, s3Shown) > 30 && s3Apart(s3Shown, s3ChosenRgb) < s3Apart(s3Plain, s3ChosenRgb),
  `and the picture shows it in that colour: ${s3Plain} before, ${s3Shown} chosen`,
);
await anna.waitForFunction((name) => document.querySelector('#iso-side')?.textContent.includes(name), s3NameA.split(' : ')[0]).catch(() => {});
check((await anna.locator('#iso-side').textContent()).includes(s3NameA.split(' : ')[0]), "the palette beside the view shows the wall's category");
await s3Click(s3At['W-sb'], 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'Ctrl and a click adds a second wall');
await anna.waitForSelector('#iso-side [data-selection-count="2"]');
pass('the palette beside the view counts two');
await s3Click(s3At['W-sa'], 'Shift');
await smWaitChosen(anna, ['W-sb'], 'Shift and a click takes the first away');
await s3Click(s3View.empty);
await smWaitChosen(anna, [], 'a click on nothing lets go of everything');

// Boxes. A window round two walls chooses both.
const s3Of = (id) => s3View.found[id];
const s3Window = s3Grow(
  {
    left: Math.min(s3Of('W-sa').left, s3Of('W-sb').left),
    right: Math.max(s3Of('W-sa').right, s3Of('W-sb').right),
    top: Math.min(s3Of('W-sa').top, s3Of('W-sb').top),
    bottom: Math.max(s3Of('W-sa').bottom, s3Of('W-sb').bottom),
  },
  6,
);
const s3Else = (area, own) => s3Mine.filter((id) => !own.includes(id) && s3Meets(area, s3Of(id)));
check(s3Else(s3Window, ['W-sa', 'W-sb']).length === 0, `no other wall's boxes reach where the window goes (${s3Else(s3Window, ['W-sa', 'W-sb']).join(', ') || 'none'})`);
await s3Box(s3Window, false);
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'a box left to right (a window) round two walls chooses both');
await shot(anna, 'anna-select-3d');
// Over half of one wall: a window has nothing wholly inside it; a crossing touches the wall.
const s3Half = { left: s3Of('W-sa').left - 6, right: (s3Of('W-sa').left + s3Of('W-sa').right) / 2, top: s3Of('W-sa').top - 6, bottom: s3Of('W-sa').bottom + 6 };
check(s3Else(s3Half, ['W-sa']).length === 0, `no other wall's boxes reach over half of W-sa (${s3Else(s3Half, ['W-sa']).join(', ') || 'none'})`);
await s3Box(s3Half, false);
await smWaitChosen(anna, [], 'a window over half a wall chooses nothing: only what is wholly inside it');
await s3Box(s3Half, true);
await smWaitChosen(anna, ['W-sa'], 'the same box right to left (a crossing) chooses the wall it touches');
// The slanted wall's boxes cover more of the screen than the wall: a corner of them where no ray meets
// anything, 4 pixels round included, no other wall's boxes reach, and clear of the view's own
// controls along its edges (as the points the section clicks are), so a press there is the view's.
const s3Sd = s3Of('W-sd');
const s3Canvas = await anna.evaluate(() => {
  const r = document.querySelector('#iso-canvas canvas').getBoundingClientRect();
  return { left: r.left + 120, right: r.right - 8, top: r.top + 48, bottom: r.bottom - 48 };
});
const s3Inside = (area) => area.left >= s3Canvas.left && area.right <= s3Canvas.right && area.top >= s3Canvas.top && area.bottom <= s3Canvas.bottom;
let s3Corner = null;
for (const [x, y, dx, dy] of [[s3Sd.left, s3Sd.top, 1, 1], [s3Sd.right, s3Sd.top, -1, 1], [s3Sd.left, s3Sd.bottom, 1, -1], [s3Sd.right, s3Sd.bottom, -1, -1]]) {
  const area = { left: Math.min(x + 2 * dx, x + 10 * dx), right: Math.max(x + 2 * dx, x + 10 * dx), top: Math.min(y + 2 * dy, y + 10 * dy), bottom: Math.max(y + 2 * dy, y + 10 * dy) };
  if (!s3Inside(area) || s3Else(area, ['W-sd']).length) continue;
  if ((await s3Look([], null, s3Grow(area, 4))).hits.length === 0) {
    s3Corner = area;
    break;
  }
}
check(s3Corner !== null, `an empty corner of the slanted wall's boxes (${JSON.stringify(s3Corner)}, in ${JSON.stringify(s3Sd)})`);
await s3Box(s3Corner, true);
await smWaitChosen(anna, [], "a crossing in the empty corner of the slanted wall's boxes chooses nothing: what is drawn counts, not its boxes");
const s3OnSd = s3Square(s3At['W-sd'], 3);
const s3OnSa = s3Square(s3At['W-sa'], 3);
check(s3Else(s3OnSd, ['W-sd']).length === 0 && s3Else(s3OnSa, ['W-sa']).length === 0, 'no other wall reaches the small boxes on the slanted wall and on W-sa');
await s3Box(s3OnSd, true);
await smWaitChosen(anna, ['W-sd'], 'a crossing on the slanted wall chooses it');
await s3Box(s3OnSa, true, 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sd'], 'with Ctrl a box adds to what is chosen');
await s3Box(s3OnSd, true, 'Shift');
await smWaitChosen(anna, ['W-sa'], 'with Shift a box takes away');

// Tab over the chain's middle wall offers the chain; a click chooses it; Esc lets go.
await s3Click(s3View.empty);
await smWaitChosen(anna, [], 'a click on nothing lets go again');
await anna.mouse.move(...s3At['W-se'], { steps: 2 });
await s3WaitTint({ 'W-se': s3Colours.lit }, "the pointer over the chain's middle wall lights it");
await anna.evaluate(() => document.activeElement?.blur());
await anna.keyboard.press('Tab');
await s3WaitTint({ 'W-sc': s3Colours.lit, 'W-se': s3Colours.lit, 'W-sf': s3Colours.lit }, 'Tab offers the chain it is joined in: all three are lit');
const s3ChainWords = `${s3Words(await asAnna('parameters/W-se'))}, and the chain it is joined in: 3 in all`;
await anna.waitForFunction((w) => document.querySelector('#hint')?.textContent === w, s3ChainWords).catch(() => {});
check((await s3Hint()) === s3ChainWords, `the status bar names the chain (${await s3Hint()})`);
await s3Click(s3At['W-se']);
await smWaitChosen(anna, ['W-sc', 'W-se', 'W-sf'], 'a click chooses all three');
await anna.keyboard.press('Escape');
await smWaitChosen(anna, [], 'Esc lets go of them');

// Chosen in 3D, chosen in the plan; Delete in 3D deletes both in one entry, and one undo brings them back.
await s3Box(s3Window, false);
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'the window chooses the two walls again');
await anna.click(`#browser [data-act="stackview"]:has(span:text-is("Select deck plan"))`);
await anna.waitForFunction(() => S.screen === 'plan');
await anna.waitForFunction(() => ['W-sa', 'W-sb'].every((id) => document.querySelector(`#pv-canvas g.element[data-id="${id}"].sel-many`)));
pass('what was chosen in 3D is marked in her plan');
await anna.click('#browser [data-act="go"][data-a="3d"]');
await anna.waitForFunction(() => S.screen === '3d');
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'and is still chosen back in 3D');
await anna.keyboard.press('Delete');
await anna.waitForFunction(() => ['W-sa', 'W-sb'].every((id) => !window.spare.three.store.has(id) && !window.spare.elements.has(id)));
pass('Delete in the 3D view deletes both walls, from the plan and from the view');
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'modify.delete');
pass('her next undo is the delete of both: one entry of the log');
await smWaitChosen(anna, [], 'what was deleted is no longer chosen');
await anna.evaluate(() => ACT.stackundo());
await anna.waitForFunction(() => ['W-sa', 'W-sb'].every((id) => window.spare.three.store.has(id) && window.spare.elements.has(id)), null, { timeout: 30000 });
pass('one undo brings both back, in the plan and in the view');

// The wall over the deck: her plan does not draw it, and the palette shows what the server reads of it.
check(!(await anna.evaluate((id) => window.spare.elements.has(id), smAway)), 'her plan does not hold the wall over the deck');
await s3Click(s3At[smAway]);
await smWaitChosen(anna, [smAway], 'a click chooses the wall over the deck');
const s3AwayView = await asAnna(`parameters/${smAway}`);
const s3AwayWords = [s3AwayView.category?.name, s3AwayView.type?.name].filter(Boolean);
await anna
  .waitForFunction(
    ([id, words]) => Boolean(document.querySelector(`#iso-side [data-held-in-3d="${id}"]`)) && words.every((w) => document.querySelector('#iso-side').textContent.includes(w)),
    [smAway, s3AwayWords],
  )
  .catch(() => {});
const s3AwaySide = await anna.locator('#iso-side').textContent();
check(
  s3AwayWords.length === 2 && s3AwayWords.every((w) => s3AwaySide.includes(w)) && (await anna.locator(`#iso-side [data-held-in-3d="${smAway}"]`).count()) === 1,
  `the palette beside the view shows its category and type, as the server reads them (${s3AwayWords.join(' : ')})`,
);
await anna.click('#iso-side [data-act="stackdeletemany"]');
await anna.waitForFunction((id) => !window.spare.three.store.has(id), smAway, { timeout: 30000 });
check(!Object.keys((await asAnna('kind/wall')).pieces).includes(smAway), "the palette's Delete deletes it: the model holds it no more, and the view drops it");
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps.undo?.cmd === 'modify.delete');
await smWaitChosen(anna, [], 'and it is no longer chosen');
await anna.evaluate(() => ACT.stackundo());
await anna.waitForFunction((id) => window.spare.three.store.has(id), smAway, { timeout: 30000 });
check(Object.keys((await asAnna('kind/wall')).pieces).includes(smAway), 'one undo brings it back, in the model and in the view');

// The left button chooses and never turns the view; Shift and the middle button turn it.
const s3Camera = () => anna.evaluate(() => window.spare.three.camera.position.toArray().map((v) => Math.round(v)).join());
const s3Still = await s3Camera();
await s3Box(s3Window, false);
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'a drag with the left button draws a box');
check((await s3Camera()) === s3Still, 'and leaves the view where it was');
await s3Click(s3View.empty);
await smWaitChosen(anna, [], 'a click on nothing lets go');
await anna.mouse.move(...s3View.empty);
await anna.keyboard.down('Shift');
await anna.mouse.down({ button: 'middle' });
await anna.mouse.move(s3View.empty[0] + 80, s3View.empty[1] + 30, { steps: 6 });
await anna.mouse.up({ button: 'middle' });
await anna.keyboard.up('Shift');
await aFrame();
check((await s3Camera()) !== s3Still, 'Shift and a drag with the middle button turns the view');
await anna.click(`#browser [data-act="stackview"]:has(span:text-is("Select deck plan"))`);
await anna.waitForFunction(() => S.screen === 'plan');
for (const [name, page] of [['Anna', anna], ['Ben', ben]]) {
  const mismatched = await page.evaluate(() => window.spare.mismatches);
  if (mismatched.length) console.log(`      bodies that differ on ${name}'s page: ${JSON.stringify(mismatched).slice(0, 2000)}`);
  check(mismatched.length === 0, `every body ${name}'s page built, after choosing in 3D, matches the server's`);
}
