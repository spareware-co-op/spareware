// A site's cells as the page reads them (job 14.16): the site and cell a tile's ID names, and
// whether a tile can be in the view's box at the cell size its site has, or at any size a site may
// have. Plain functions, no page: server/tests/browser/check_site_cells.mjs checks them in Node.

/** A tile's ID is `<site>.t.<i>_<j>`, a cell's points `<site>.p.<i>_<j>` (construct-site's FORMAT.md). */
const TILE_ID = /^(.+)\.t\.(-?\d+)_(-?\d+)$/;
// construct-site's least and most cell sizes, in millimetres.
const LEAST_CELL_MM = 10_000;
const MOST_CELL_MM = 300_000;

/** The site and cell a tile's ID names, `{ site, i, j }`; null for any other ID. */
function tileOf(id) {
  const found = TILE_ID.exec(String(id));
  return found ? { site: found[1], i: Number(found[2]), j: Number(found[3]) } : null;
}

/** The ID of the record holding the points of cell `i`, `j` of `site`. */
const pointsIdOf = (site, i, j) => `${site}.p.${i}_${j}`;

/** Whether a cell of a size from `from` to `to` puts column (or row) `k` between `lo` and `hi`, ends included. */
function reaches(k, lo, hi, from, to) {
  let [least, most] = [from, to];
  // k·c ≤ hi and (k + 1)·c ≥ lo, each a bound on the size c.
  for (const [a, b, below] of [
    [k, hi, true],
    [k + 1, lo, false],
  ]) {
    if (a === 0) {
      if (below ? b < 0 : b > 0) return false;
    } else if ((a > 0) === below) most = Math.min(most, b / a);
    else least = Math.max(least, b / a);
  }
  return least <= most;
}

/**
 * Whether the tile `id` can be in the box `[x0, y0, x1, y1]` (millimetres): its cell's square
 * meets it, at the cell size `sizeMm`, or at any size a site may have when that is not known.
 * `undefined` for an ID that is not a tile's.
 */
function inBox(id, box, sizeMm) {
  const tile = tileOf(id);
  if (!tile) return undefined;
  const [x0, y0, x1, y1] = box;
  const [from, to] = sizeMm === undefined ? [LEAST_CELL_MM, MOST_CELL_MM] : [sizeMm, sizeMm];
  return reaches(tile.i, x0, x1, from, to) && reaches(tile.j, y0, y1, from, to);
}

export { LEAST_CELL_MM, MOST_CELL_MM, inBox, pointsIdOf, reaches, tileOf };
