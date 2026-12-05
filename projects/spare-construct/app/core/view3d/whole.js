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
// and the rest carry on. Asking for what it already holds, unchanged, makes no new piece.
//
// - Cancelling. `clear()` (the model is closed or another opened) and `pause()` (the 3D view is left)
//   drop every request still waiting in the queue and abort every one in flight (`get` is handed an
//   AbortSignal), so nothing more is asked for and nothing that arrives late is taken in. `resume()`
//   (the view is shown again) reads the cells again if anything was stopped: what is held is kept
//   and not fetched again, what was missed comes.
// - Failing requests. A request that fails for a reason that may pass (the network, a 5xx) is tried
//   again after a wait that doubles, `TRIES` in all (`stats().retries` counts them). A group of cells
//   that still fails is counted in `stats().groups_failed` with `stats().error` saying why, and the
//   other groups are read all the same (the view shows the words: feeders/model.js). A reload that
//   could not read every group removes nothing.
// - A stale hash. The server answers a display request per hash: those it found, and those it no
//   longer has (the model was built again between the cells answer and the displays answer). The
//   elements of a hash that went stale are asked for again, their cells read once more for their new
//   hashes, at most `STALE_ROUNDS` times; what is still stale after that is counted as failed.
// - Whatever a load or a refresh was fetching when the model was let go is dropped on arrival, and
//   an element deleted while its refresh was in flight stays deleted.
//
// What it does not do. It does not draw, and does not know the store, the page or the log: the
// server's `get` is handed in, and `make(entry)` turns what the server said of an element into the
// piece the store takes (or null for one that is not drawn); `kindOf(id)` may say an element's kind
// where the server's row does not (a refresh), and `changed()` says that something arrived.
//
// Depends on: nothing of the page but placement.js (a stored placement's two spellings). The routes are core/view3d's server side (server/src/scene_*.rs).

import { placementMm } from '../placement.js';

const MOST_CELLS = 256; // what the server's cells route takes at once (server/src/scene_cells.rs)
const AT_ONCE = 6; // requests in flight
const DISPLAYS_AT_ONCE = 32; // displays asked for in one request (the server takes 64)
const CELL = 5000; // mm: the server's cells are 5 m
const AT_ONCE_REFRESH = 24; // elements a checkpoint may name before it is cheaper to read the cells again
const TRIES = 4; // a request is tried this many times in all (the first, then three more)
const FIRST_WAIT = 500; // ms before the first try again; each wait after it is twice the one before
const STALE_ROUNDS = 2; // times the elements whose display hash went stale are asked for again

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
  const { x, y, z } = placementMm(entry.placement);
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

/** The error of a request that was dropped from the queue or aborted. */
const cancelled = () => Object.assign(new Error('the request was cancelled'), { cancelled: true });

/** The error of a display the server no longer has under the hash a cells answer gave. */
const gone = (hash) => Object.assign(new Error(`the server no longer has display ${hash}`), { stale: true });

/** Whether a request that failed with `error` may pass if tried again: not a refusal (4xx, but not "too many" or "too slow"), not a cancel. */
function mayPass(error) {
  if (error.cancelled || error.stale || error.name === 'AbortError') return false;
  const status = error.status;
  return !(status >= 400 && status < 500) || status === 408 || status === 429;
}

/** Waits `ms`, or fails with the cancel error as soon as `signal` aborts. */
function sleepFor(ms, signal) {
  return new Promise((done, failed) => {
    if (signal.aborted) {
      failed(cancelled());
      return;
    }
    const stop = () => {
      clearTimeout(timer);
      failed(cancelled());
    };
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', stop);
      done();
    }, ms);
    signal.addEventListener('abort', stop, { once: true });
  });
}

/**
 * A queue that lets `limit` jobs run at once, first come first served. `run(job)` calls
 * `job(signal)`; `stop()` drops every job still waiting (each fails with the cancel error) and
 * aborts `signal`, which the jobs in flight were handed, and no job begun after it runs.
 */
function lane(limit) {
  const controller = new AbortController();
  const { signal } = controller;
  let running = 0;
  const waiting = [];
  const next = () => {
    if (running >= limit || waiting.length === 0) return;
    running += 1;
    const { job, done, failed } = waiting.shift();
    Promise.resolve()
      .then(() => {
        if (signal.aborted) throw cancelled();
        return job(signal);
      })
      .then(done, failed)
      .finally(() => {
        running -= 1;
        next();
      });
  };
  return {
    signal,
    run: (job) =>
      new Promise((done, failed) => {
        if (signal.aborted) {
          failed(cancelled());
          return;
        }
        waiting.push({ job, done, failed });
        next();
      }),
    stop() {
      controller.abort();
      for (const { failed } of waiting.splice(0)) failed(cancelled());
    },
  };
}

/**
 * Makes the model's keeper.
 *
 * @param {object} options
 * @param {(path: string, options: { signal: AbortSignal }) => Promise<object>} options.get the server's answer to a path, as JSON; it should abort the request when the signal does.
 * @param {(entry: object) => object | null} options.make the piece for an element, or null to leave
 *   it out. `entry` is { id, kind, level, elevation, placement, body, bounds, display }: `elevation`
 *   is the server's stored length text (or undefined), `placement` where its shape sits up from its
 *   level, `display` its finest display as the server stores it.
 * @param {(id: string) => string | undefined} [options.kindOf] what kind element `id` is, when the page
 *   knows it; otherwise a refresh reads the element's record for it.
 * @param {(urgent?: boolean) => void} [options.changed] told when something arrived (`true` for the first element of the model and for the end of the load, which are not worth holding back).
 * @param {() => number} [options.now] a clock in ms, for the figures in `stats()`.
 * @param {(ms: number, signal: AbortSignal) => Promise<void>} [options.sleep] waits `ms` between tries of a failed request (and fails when `signal` aborts), for a test.
 */
export function createWhole({
  get,
  make,
  kindOf = () => undefined,
  changed = () => {},
  now = () => performance.now(),
  sleep = sleepFor,
}) {
  const pieces = new Map(); // element id -> the piece `make` gave
  const signatures = new Map(); // element id -> what it was made from, so the same again makes nothing
  const touched = new Map(); // element id -> the tick it last arrived at, so a reload does not drop a newer one
  const dirty = new Set(); // ids whose piece is new or changed since `take()`
  const goneIds = new Set(); // ids removed since `take()`
  const deleted = new Map(); // element id -> the tick it was deleted at, so a refresh begun before it is dropped
  const owed = new Set(); // ids a refresh was asked for while paused
  let displays = new Map(); // display hash -> its answer, while a load or refresh is fetching
  let base = null; // the model's route, `/api/projects/<p>/models/<m>`
  let epoch = 0; // bumped when the model is let go or paused: older answers are dropped
  let tick = 0;
  let box = null; // the occupied cells' box in plan, model mm: { min: [x, y], max: [x, y] }
  let inFlight = 0; // loads and refreshes begun and not finished
  let paused = false; // the view is away: nothing is asked for
  let interrupted = false; // something was stopped by a pause: the cells are read again on resume
  let line = lane(AT_ONCE);
  const figures = blank();

  function blank() {
    return {
      cells: 0, groups: 0, groups_done: 0, groups_failed: 0, elements_listed: 0, displays_fetched: 0, requests: 0,
      retries: 0, stale: 0, failed: 0, refreshed: 0, reloads: 0, started: null, first_piece: null, done: null, error: null,
    };
  }

  /**
   * The server's answer to `path`, as JSON. A request that fails in a way that may pass is tried
   * again after a wait that doubles (`FIRST_WAIT`, twice that, ...), `TRIES` times in all; one that
   * is cancelled (the model let go, the view left) fails at once with an error whose `cancelled` is true.
   */
  async function fetchJson(path) {
    const mine = line;
    let wait = FIRST_WAIT;
    for (let attempt = 1; ; attempt += 1) {
      figures.requests += 1;
      try {
        const answer = await mine.run((signal) => get(path, { signal }));
        if (mine.signal.aborted) throw cancelled();
        return answer;
      } catch (error) {
        if (mine.signal.aborted) throw cancelled();
        if (attempt >= TRIES || !mayPass(error)) throw error;
        figures.retries += 1;
        await sleep(wait, mine.signal);
        wait *= 2;
      }
    }
  }

  /**
   * Asks for the displays `hashes` that are not held or on their way, `DISPLAYS_AT_ONCE` to a request
   * (the server's batch route: one pass over the model's rows for all of them, where one request each
   * was a pass each). Each becomes a promise for its display in `displays`. The server says which
   * hashes it has not (`missing`: the model was built again since the cells answer): that display's
   * promise fails with an error whose `stale` is true, and the rest of its request is taken. A request that
   * fails fails each display in it. None is remembered failed: the next ask tries again.
   */
  function wantDisplays(hashes) {
    const fresh = [...new Set(hashes)].filter((hash) => !displays.has(hash));
    for (let at = 0; at < fresh.length; at += DISPLAYS_AT_ONCE) {
      const chunk = fresh.slice(at, at + DISPLAYS_AT_ONCE);
      figures.displays_fetched += chunk.length;
      const answer = fetchJson(`${base}/displays?hashes=${chunk.join(',')}`);
      for (const hash of chunk) {
        const one = answer.then((all) => {
          if (all?.found && Object.hasOwn(all.found, hash)) return all.found[hash];
          throw gone(hash);
        });
        displays.set(hash, one);
        one.catch(() => {
          if (displays.get(hash) === one) displays.delete(hash);
        });
      }
    }
  }

  /** A display by its hash: asked for now if it was not asked for already. */
  function displayOf(hash) {
    wantDisplays([hash]);
    return displays.get(hash);
  }

  const signature = (entry) => {
    const { x, y, z } = placementMm(entry.placement);
    return `${entry.body}|${entry.displayId}|${x},${y},${z}|${entry.elevation ?? ''}|${entry.kind}`;
  };

  /** Whether the piece held for a listed element is already what the server lists now. */
  const held = (listed, ref) =>
    pieces.has(listed.id) && signatures.get(listed.id) === signature({ ...listed, displayId: ref.id });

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
      if (pieces.delete(entry.id)) goneIds.add(entry.id);
      signatures.delete(entry.id);
      dirty.delete(entry.id);
      changed();
      return;
    }
    pieces.set(entry.id, piece);
    signatures.set(entry.id, sign);
    dirty.add(entry.id);
    goneIds.delete(entry.id);
    const first = figures.first_piece === null;
    if (first) figures.first_piece = now() - figures.started;
    changed(first);
  }

  /**
   * One element of a cells answer: its display is fetched, then it is adopted (an element held
   * already as the server lists it now is only noted as seen, and its display is not fetched). Gives
   * 'stale' when the server no longer has the display under that hash, for the caller to ask again.
   */
  async function addListed(listed, mine, began) {
    const ref = listed.displays?.[0]; // finest first
    if (!ref || mine !== epoch || (deleted.get(listed.id) ?? 0) > began) return undefined;
    if (held(listed, ref)) {
      tick += 1;
      touched.set(listed.id, tick);
      return undefined;
    }
    try {
      const display = await displayOf(ref.id);
      adopt({
        id: listed.id, kind: listed.kind, level: listed.level, elevation: listed.elevation, placement: listed.placement,
        body: listed.body, bounds: listed.bounds, displayId: ref.id, display,
      }, mine, began);
    } catch (error) {
      if (mine !== epoch || error.cancelled) return undefined; // let go meanwhile: nothing to count
      if (error.stale) return 'stale';
      figures.failed += 1;
      figures.error ??= `${listed.id}: ${error.message}`;
    }
    return undefined;
  }

  /**
   * The elements of one group's answer `view`, each made a piece once its display is here. Those
   * whose display hash went stale are asked for again: the group's cells are read once more (for the
   * hashes the server has now) and those elements taken from it, at most `STALE_ROUNDS` times, after
   * which what is still stale is counted failed.
   */
  async function readGroup(group, view, mine, began, seen, cellsPath) {
    for (const listed of view.elements) {
      figures.elements_listed += 1;
      seen?.add(listed.id);
    }
    let elements = view.elements;
    for (let round = 0; ; round += 1) {
      // The displays of the whole group are asked for together, before any element waits on its own.
      wantDisplays(elements.filter((l) => l.displays?.[0] && !held(l, l.displays[0])).map((l) => l.displays[0].id));
      const outcomes = await Promise.all(elements.map((listed) => addListed(listed, mine, began)));
      if (mine !== epoch) return;
      const lost = elements.filter((_, n) => outcomes[n] === 'stale');
      if (lost.length === 0) return;
      figures.stale += lost.length;
      let again = null;
      if (round < STALE_ROUNDS) {
        try {
          again = await fetchJson(cellsPath(group));
        } catch (error) {
          if (mine !== epoch || error.cancelled) return;
          figures.error ??= `${lost[0].id}: ${error.message}`;
        }
        if (mine !== epoch) return;
      }
      if (!again) {
        figures.failed += lost.length;
        figures.error ??= `${lost[0].id}: its display changed again and again`;
        return;
      }
      const wanted = new Set(lost.map((listed) => listed.id));
      elements = again.elements.filter((listed) => wanted.has(listed.id));
    }
  }

  /**
   * The reading of the model: its cells, then their elements, nearest the middle first. Gives
   * whether every group of cells was read (a group that fails after its tries is counted, and the
   * others are read all the same).
   */
  async function readAll(mine, seen) {
    const began = tick;
    const root = base;
    const { cells } = await fetchJson(`${root}/cells/occupied`);
    if (mine !== epoch) return false;
    const groups = cellGroups(cells);
    figures.cells = cells.length;
    figures.groups = groups.length;
    if (cells.length > 0) {
      const { min, max } = reach(cells);
      box = { min: [min[0] * CELL, min[1] * CELL], max: [(max[0] + 1) * CELL, (max[1] + 1) * CELL] };
      changed();
    }
    const cellsPath = (group) => `${root}/cells?cells=${group.map(([x, y]) => `${x}:${y}`).join(',')}`;
    let complete = true;
    const tasks = [];
    for (const group of groups) {
      let view;
      try {
        view = await fetchJson(cellsPath(group));
      } catch (error) {
        if (mine !== epoch || error.cancelled) return false;
        complete = false;
        figures.groups_failed += 1;
        figures.error ??= `${group.length} cells from ${group[0].join(':')}: ${error.message}`;
        continue;
      }
      if (mine !== epoch) return false;
      figures.groups_done += 1;
      tasks.push(readGroup(group, view, mine, began, seen, cellsPath));
    }
    await Promise.all(tasks);
    return complete;
  }

  /** What a load or a refresh does once it ends, whether it worked or not. */
  function ended(mine) {
    if (mine !== epoch) return; // the model was let go meanwhile: `clear` has already counted nothing in flight
    inFlight -= 1;
    if (inFlight === 0) displays = new Map();
  }

  /** Drops every request waiting and aborts every one in flight; what arrives of them later is not taken in. */
  function stopAsking() {
    epoch += 1;
    line.stop();
    line = lane(AT_ONCE);
    displays = new Map();
    inFlight = 0;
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
        if (mine === epoch && !error.cancelled) figures.error = error.message;
      } finally {
        ended(mine);
      }
      changed(true);
    },

    /**
     * Reads every cell again (a change too big to ask for one element at a time): what changed is
     * replaced, what is no longer there is removed (only when every group could be read), and
     * nothing is made again that is the same. A reader's earlier failures are forgotten: this is a
     * new try.
     */
    async reload() {
      if (paused) {
        interrupted = true;
        return;
      }
      const mine = epoch;
      const from = tick;
      const seen = new Set();
      figures.reloads += 1;
      figures.failed = 0;
      figures.groups_failed = 0;
      figures.error = null;
      inFlight += 1;
      try {
        const complete = await readAll(mine, seen);
        if (mine !== epoch) return;
        figures.done ??= now() - figures.started;
        if (complete) {
          for (const id of [...pieces.keys()]) {
            if (!seen.has(id) && (touched.get(id) ?? 0) <= from) this.remove(id);
          }
        }
      } catch (error) {
        if (mine === epoch && !error.cancelled) figures.error = error.message;
      } finally {
        ended(mine);
      }
      changed();
    },

    /**
     * Reads the elements `ids` as the server has them now, and takes in each that builds. Many at
     * once is read as every cell again. While paused it asks nothing: the ids are read when the view
     * is shown again.
     */
    async refresh(ids) {
      const list = [...new Set(ids)];
      if (!base || list.length === 0) return;
      if (paused) {
        for (const id of list) owed.add(id);
        return;
      }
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
            if (mine !== epoch || error.cancelled) return; // let go or paused meanwhile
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
      owed.delete(id);
      if (pieces.delete(id)) {
        goneIds.add(id);
        changed();
      }
    },

    /**
     * The 3D view is left: every request waiting is dropped and every one in flight aborted, and
     * nothing is asked for until `resume()`. What is held stays held.
     */
    pause() {
      if (paused) return;
      paused = true;
      if (base === null || inFlight === 0) return;
      interrupted = true; // a load, a reload or a refresh was cut short
      stopAsking();
    },

    /**
     * The 3D view is shown again: if a pause cut anything short, every cell is read again (what is
     * held and unchanged is not fetched again); else the refreshes asked for meanwhile are made.
     * Gives the promise of that reading, or nothing when there was none to make.
     */
    resume() {
      if (!paused) return undefined;
      paused = false;
      if (base === null) return undefined;
      const ids = [...owed];
      owed.clear();
      if (interrupted) {
        interrupted = false;
        return this.reload();
      }
      return ids.length > 0 ? this.refresh(ids) : undefined;
    },

    /** Lets the model go: nothing held, every request dropped or aborted, nothing in flight is taken in when it arrives. */
    clear() {
      for (const id of pieces.keys()) goneIds.add(id);
      stopAsking();
      pieces.clear();
      signatures.clear();
      touched.clear();
      dirty.clear();
      deleted.clear();
      owed.clear();
      paused = false;
      interrupted = false;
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
      for (const id of taken.gone) if (!pieces.has(id)) goneIds.add(id);
    },

    /** The ids whose piece is new or changed, and the ids removed, since the last call; both are cleared. */
    take() {
      const taken = { dirty: [...dirty], gone: [...goneIds] };
      dirty.clear();
      goneIds.clear();
      return taken;
    },

    /** Whether the model has all come and nothing is being fetched (not while a pause has cut a reading short). */
    get settled() {
      return base !== null && inFlight === 0 && !interrupted;
    },

    /** Figures for tests and for the measuring: what was asked, listed, fetched, failed, tried again, paused. */
    stats: () => ({
      ...figures, elements: pieces.size, settled: base !== null && inFlight === 0 && !interrupted, paused,
    }),
  };
}
