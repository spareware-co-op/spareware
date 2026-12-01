// The whole model for the 3D view, fetched by cell (piece A118): what the model feeder
// (feeders/model.js) holds between the server and the scene store.
//
// What it does. It asks the server which 5 m cells the model occupies (`/cells/occupied`), then
// for the elements in them, nearest the middle first, in groups the server's cells route takes
// (`/cells?cells=`: each element's kind, where it stands, its body and its displays by hash), then
// each element's finest display by its hash, 32 hashes to a request (`/displays?hashes=`; a display
// that elements share is fetched once). Each element becomes
// a piece as soon as its display is here, so the picture fills from the middle out. After that it
// keeps itself right from the log: `refresh(ids)` reads the elements the server built again
// (`/shape/<id>?lod=0`, which carries the display too), `remove(id)` forgets a deleted one, and
// `reload()` reads every cell again when too much changed to ask one element at a time.
//
// What it promises. A request never waits on another's display, and at most `AT_ONCE` are in flight
// (a browser's own limit per server is 6). A piece is made only when its display is here; one that
// fails (a display or a row the server does not answer) is left out and counted in `stats().failed`,
// and the rest carry on. Whatever a load or a refresh was fetching when the model was let go
// (`clear`) is dropped on arrival. An element deleted while its refresh was in flight stays deleted.
// Asking for what it already holds, unchanged, makes no new piece.
//
// What it does not do. It does not draw, and does not know the store, the page or the log: the
// server's `get` is handed in, and `make(entry)` turns what the server said of an element into the
// piece the store takes (or null for one that is not drawn); `kindOf(id)` may say an element's kind
// where the server's row does not (a refresh), and `changed()` says that something arrived.
//
// Depends on: nothing of the page. The routes are core/view3d's server side (server/src/scene_*.rs).

const MOST_CELLS = 256; // what the server's cells route takes at once (server/src/scene_cells.rs)
const AT_ONCE = 6; // requests in flight
const DISPLAYS_AT_ONCE = 32; // displays asked for in one request (the server takes 64)
const CELL = 5000; // mm: the server's cells are 5 m
const AT_ONCE_REFRESH = 24; // elements a checkpoint may name before it is cheaper to read the cells again

/**
 * The piece the scene store takes for what the server says of an element: its finest display as its
 * shape, standing where the server seated it, up at its height above the project's zero (the stored
 * `elevation` is its level's height plus its offset; the placement's z is up from there).
 *
 * @param {object} entry what `createWhole` hands `make`: { id, kind, elevation, placement, body, bounds, display }.
 * @param {(stored: string) => number} mm a stored length's millimetres.
 */
export function pieceFor(entry, mm) {
  const height = entry.elevation ? mm(entry.elevation) : 0;
  const { x, y, z } = entry.placement;
  return {
    el: { id: entry.id, kind: entry.kind, placement: { x, y, z: z + height } },
    shape: { body: entry.body, bounds: entry.bounds, displays: [entry.display] },
  };
}

/**
 * Makes `ask` something that may be called as often as things arrive but runs at most once every
 * `every` ms (the first call at once, a later one held until the time is up, the last one never
 * lost); `ask(true)` is not held back (the first element of a model, and the end of its load). While a model is arriving the view is asked for a frame this way: a frame drawn in
 * software costs 100 ms or more, and one for every arrival starves the requests that bring the
 * rest (measured in the notes of the pull request). `now` and `later` are the clock and the
 * timer, for a test.
 *
 * @param {() => void} ask what to run.
 * @returns {(urgent?: boolean) => void} the call to make as things arrive.
 * @param {number} [every] the least ms between two runs.
 */
export function paced(ask, every = 250, now = () => performance.now(), later = (work, ms) => setTimeout(work, ms)) {
  let last = -Infinity;
  let waiting = false;
  return (urgent = false) => {
    const here = now();
    if (urgent || here - last >= every) {
      last = here;
      ask();
    } else if (!waiting) {
      waiting = true;
      later(() => {
        waiting = false;
        last = now();
        ask();
      }, every - (here - last));
    }
  };
}

/** The lowest and highest x and y of `cells`, as { min: [x, y], max: [x, y] } (a loop, not Math.min over a list: a model may have more cells than a call takes arguments). */
function reach(cells) {
  const low = [Infinity, Infinity];
  const high = [-Infinity, -Infinity];
  for (const cell of cells) {
    for (const k of [0, 1]) {
      if (cell[k] < low[k]) low[k] = cell[k];
      if (cell[k] > high[k]) high[k] = cell[k];
    }
  }
  return { min: low, max: high };
}

/** The cells as the groups to ask for, the ones nearest the middle of them first. */
export function cellGroups(cells) {
  if (cells.length === 0) return [];
  const { min, max } = reach(cells);
  const middle = [0, 1].map((k) => (min[k] + max[k]) / 2);
  const away = (cell) => Math.hypot(cell[0] - middle[0], cell[1] - middle[1]);
  const near = [...cells].sort((a, b) => away(a) - away(b) || a[0] - b[0] || a[1] - b[1]);
  const groups = [];
  for (let at = 0; at < near.length; at += MOST_CELLS) groups.push(near.slice(at, at + MOST_CELLS));
  return groups;
}

/** A queue that lets `limit` jobs run at once, first come first served. */
function pool(limit) {
  let running = 0;
  const waiting = [];
  const next = () => {
    if (running >= limit || waiting.length === 0) return;
    running += 1;
    const { job, done, failed } = waiting.shift();
    Promise.resolve().then(job).then(done, failed).finally(() => {
      running -= 1;
      next();
    });
  };
  return (job) =>
    new Promise((done, failed) => {
      waiting.push({ job, done, failed });
      next();
    });
}

/**
 * Makes the model's keeper.
 *
 * @param {object} options
 * @param {(path: string) => Promise<object>} options.get the server's answer to a path, as JSON.
 * @param {(entry: object) => object | null} options.make the piece for an element, or null to leave
 *   it out. `entry` is { id, kind, level, elevation, placement, body, bounds, display }: `elevation`
 *   is the server's stored length text (or undefined), `placement` where its shape sits up from its
 *   level, `display` its finest display as the server stores it.
 * @param {(id: string) => string | undefined} [options.kindOf] what kind element `id` is, when the page
 *   knows it; otherwise a refresh reads the element's record for it.
 * @param {(urgent?: boolean) => void} [options.changed] told when something arrived (`true` for the first element of the model and for the end of the load, which are not worth holding back).
 * @param {() => number} [options.now] a clock in ms, for the figures in `stats()`.
 */
export function createWhole({ get, make, kindOf = () => undefined, changed = () => {}, now = () => performance.now() }) {
  const pieces = new Map(); // element id -> the piece `make` gave
  const signatures = new Map(); // element id -> what it was made from, so the same again makes nothing
  const touched = new Map(); // element id -> the tick it last arrived at, so a reload does not drop a newer one
  const dirty = new Set(); // ids whose piece is new or changed since `take()`
  const gone = new Set(); // ids removed since `take()`
  const deleted = new Map(); // element id -> the tick it was deleted at, so a refresh begun before it is dropped
  let displays = new Map(); // display hash -> its answer, while a load or refresh is fetching
  let base = null; // the model's route, `/api/projects/<p>/models/<m>`
  let epoch = 0; // bumped when the model is let go: older answers are dropped
  let tick = 0;
  let box = null; // the occupied cells' box in plan, model mm: { min: [x, y], max: [x, y] }
  let inFlight = 0; // loads and refreshes begun and not finished
  const run = pool(AT_ONCE);
  const figures = blank();

  function blank() {
    return {
      cells: 0, groups: 0, groups_done: 0, elements_listed: 0, displays_fetched: 0, requests: 0, failed: 0,
      refreshed: 0, reloads: 0, started: null, first_piece: null, done: null, error: null,
    };
  }

  const fetchJson = (path) => {
    figures.requests += 1;
    return run(() => get(path));
  };

  /**
   * Asks for the displays `hashes` that are not held or on their way, `DISPLAYS_AT_ONCE` to a request
   * (the server's batch route: one pass over the model's rows for all of them, where one request each
   * was a pass each). Each becomes a promise for its display in `displays`; a request that fails
   * fails each display in it, and none is remembered failed: the next ask tries again.
   */
  function wantDisplays(hashes) {
    const fresh = [...new Set(hashes)].filter((hash) => !displays.has(hash));
    for (let at = 0; at < fresh.length; at += DISPLAYS_AT_ONCE) {
      const chunk = fresh.slice(at, at + DISPLAYS_AT_ONCE);
      figures.displays_fetched += chunk.length;
      const answer = fetchJson(`${base}/displays?hashes=${chunk.join(',')}`);
      for (const hash of chunk) {
        const one = answer.then((all) => {
          if (!(hash in all)) throw new Error(`the server sent no display ${hash}`);
          return all[hash];
        });
        displays.set(hash, one);
        one.catch(() => displays.delete(hash));
      }
    }
  }

  /** A display by its hash: asked for now if it was not asked for already. */
  function displayOf(hash) {
    wantDisplays([hash]);
    return displays.get(hash);
  }

  const signature = (entry) =>
    `${entry.body}|${entry.displayId}|${entry.placement.x},${entry.placement.y},${entry.placement.z}|${entry.elevation ?? ''}|${entry.kind}`;

  /**
   * Takes an element in as a piece (or out, when `make` says it is not drawn). `began` is the tick
   * its answer was asked at: an element deleted after that is not brought back by a reading that
   * began before it was deleted.
   */
  function adopt(entry, mine, began) {
    if (mine !== epoch || (deleted.get(entry.id) ?? 0) > began) return;
    tick += 1;
    touched.set(entry.id, tick);
    deleted.delete(entry.id);
    const sign = signature(entry);
    if (signatures.get(entry.id) === sign && pieces.has(entry.id)) return;
    const piece = make(entry);
    if (!piece) {
      if (pieces.delete(entry.id)) gone.add(entry.id);
      signatures.delete(entry.id);
      dirty.delete(entry.id);
      changed();
      return;
    }
    pieces.set(entry.id, piece);
    signatures.set(entry.id, sign);
    dirty.add(entry.id);
    gone.delete(entry.id);
    const first = figures.first_piece === null;
    if (first) figures.first_piece = now() - figures.started;
    changed(first);
  }

  /** One element of a cells answer: its display is fetched, then it is adopted. */
  async function addListed(listed, mine, began) {
    const ref = listed.displays?.[0]; // finest first
    if (!ref) return;
    try {
      const display = await displayOf(ref.id);
      adopt({
        id: listed.id, kind: listed.kind, level: listed.level, elevation: listed.elevation, placement: listed.placement,
        body: listed.body, bounds: listed.bounds, displayId: ref.id, display,
      }, mine, began);
    } catch (error) {
      figures.failed += 1;
      figures.error ??= `${listed.id}: ${error.message}`;
    }
  }

  /** The reading of the model: its cells, then their elements, nearest the middle first. */
  async function readAll(mine, seen) {
    const began = tick;
    const { cells } = await fetchJson(`${base}/cells/occupied`);
    if (mine !== epoch) return;
    const groups = cellGroups(cells);
    figures.cells = cells.length;
    figures.groups = groups.length;
    if (cells.length > 0) {
      const { min, max } = reach(cells);
      box = { min: [min[0] * CELL, min[1] * CELL], max: [(max[0] + 1) * CELL, (max[1] + 1) * CELL] };
      changed();
    }
    const tasks = [];
    for (const group of groups) {
      const view = await fetchJson(`${base}/cells?cells=${group.map(([x, y]) => `${x}:${y}`).join(',')}`);
      if (mine !== epoch) return;
      figures.groups_done += 1;
      // The displays of the whole group are asked for together, before any element waits on its own.
      wantDisplays(view.elements.map((listed) => listed.displays?.[0]?.id).filter(Boolean));
      for (const listed of view.elements) {
        figures.elements_listed += 1;
        seen?.add(listed.id);
        tasks.push(addListed(listed, mine, began));
      }
    }
    await Promise.all(tasks);
  }

  /** What a load or a refresh does once it ends, whether it worked or not. */
  function ended(mine) {
    if (mine !== epoch) return; // the model was let go meanwhile: `clear` has already counted nothing in flight
    inFlight -= 1;
    if (inFlight === 0) displays = new Map();
  }

  return {
    /** Begins reading the model at `route` (`/api/projects/<p>/models/<m>`); resolves when it has all come. */
    async load(route) {
      this.clear();
      base = route;
      const mine = epoch;
      figures.started = now();
      inFlight += 1;
      try {
        await readAll(mine, null);
        if (mine === epoch) figures.done = now() - figures.started;
      } catch (error) {
        if (mine === epoch) figures.error = error.message;
      } finally {
        ended(mine);
      }
      changed(true);
    },

    /**
     * Reads every cell again (a change too big to ask for one element at a time): what changed is
     * replaced, what is no longer there is removed, and nothing is made again that is the same.
     */
    async reload() {
      const mine = epoch;
      const from = tick;
      const seen = new Set();
      figures.reloads += 1;
      inFlight += 1;
      try {
        await readAll(mine, seen);
        if (mine !== epoch) return;
        for (const id of [...pieces.keys()]) {
          if (!seen.has(id) && (touched.get(id) ?? 0) <= from) this.remove(id);
        }
      } catch (error) {
        if (mine === epoch) figures.error = error.message;
      } finally {
        ended(mine);
      }
      changed();
    },

    /**
     * Reads the elements `ids` as the server has them now, and takes in each that builds. Many at
     * once is read as every cell again.
     */
    async refresh(ids) {
      const list = [...new Set(ids)];
      if (!base || list.length === 0) return;
      if (list.length > AT_ONCE_REFRESH) {
        await this.reload();
        return;
      }
      const mine = epoch;
      const began = ++tick;
      inFlight += 1;
      try {
        await Promise.all(list.map(async (id) => {
          try {
            const answer = await fetchJson(`${base}/shape/${id}?lod=0`);
            if (mine !== epoch || (deleted.get(id) ?? 0) > began) return;
            const { built, display } = answer;
            const shape = built?.result?.shape;
            if (!shape || !display) {
              this.remove(id); // it no longer builds
              return;
            }
            let kind = kindOf(id);
            let placement = built.placement;
            if (!kind || !placement) {
              const record = await fetchJson(`${base}/record/${built.input}`);
              if (mine !== epoch || (deleted.get(id) ?? 0) > began) return;
              kind ??= record.kind;
              placement ??= record.placement;
            }
            figures.refreshed += 1;
            adopt({
              id, kind, level: built.level, elevation: built.elevation, placement, body: shape.body, bounds: shape.bounds,
              displayId: shape.displays?.[0]?.id ?? shape.body, display,
            }, mine, began);
          } catch (error) {
            if (error.status === 404) {
              this.remove(id); // the server has nothing for it
              return;
            }
            figures.failed += 1;
            figures.error ??= `${id}: ${error.message}`;
          }
        }));
      } finally {
        ended(mine);
      }
      changed();
    },

    /** Forgets element `id` (deleted, or no longer built). */
    remove(id) {
      deleted.set(id, ++tick);
      signatures.delete(id);
      touched.delete(id);
      dirty.delete(id);
      if (pieces.delete(id)) {
        gone.add(id);
        changed();
      }
    },

    /** Lets the model go: nothing held, nothing in flight is taken in when it arrives. */
    clear() {
      epoch += 1;
      for (const id of pieces.keys()) gone.add(id);
      pieces.clear();
      signatures.clear();
      touched.clear();
      dirty.clear();
      deleted.clear();
      displays = new Map();
      inFlight = 0;
      base = null;
      box = null;
      Object.assign(figures, blank());
    },

    /** The pieces held, by element id. */
    pieces,

    /** The box the model's occupied cells make in plan, model mm as { min: [x, y], max: [x, y] }; null before they have come. */
    get box() {
      return box;
    },

    /** Gives back what `take()` returned, when the caller could not use it: it is returned by the next `take()`. */
    giveBack(taken) {
      for (const id of taken.dirty) if (pieces.has(id)) dirty.add(id);
      for (const id of taken.gone) if (!pieces.has(id)) gone.add(id);
    },

    /** The ids whose piece is new or changed, and the ids removed, since the last call; both are cleared. */
    take() {
      const taken = { dirty: [...dirty], gone: [...gone] };
      dirty.clear();
      gone.clear();
      return taken;
    },

    /** Whether the model has all come and nothing is being fetched. */
    get settled() {
      return base !== null && inFlight === 0;
    },

    /** Figures for tests and for the measuring: what was asked, listed, fetched, failed. */
    stats: () => ({ ...figures, elements: pieces.size, settled: base !== null && inFlight === 0 }),
  };
}
