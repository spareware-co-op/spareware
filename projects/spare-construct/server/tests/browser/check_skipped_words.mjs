// What the page says of what the server left out of a drawing (app/tools/project/skipped.js:
// skippedWords): elements not drawn as before, and a hatch left out as too dense at this scale said
// once for each material with its count of regions. No browser needed; the list's own shape is the
// server's test in server/src/plan.rs.
//
//   node check_skipped_words.mjs   (run by the workflow construct-server.yml, job page-checks)
import assert from 'node:assert/strict';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const { skippedWords } = await import(pathToFileURL(resolve(here, '../../../app/tools/project/skipped.js')).href);

const element = (id) => ({ kind: 'element', element: id, why: 'no', regions: 1 });
const hatch = (id, regions) => ({ kind: 'hatch', element: id, why: 'too dense', regions });

assert.equal(skippedWords([]), '');
// An entry with no kind (an older server) is an element not drawn.
assert.equal(skippedWords([{ element: 'W-1', why: 'x' }, element('W-2')]), 'Not drawn: W-1, W-2.');
// A hatch is not "not drawn": it is said plainly, once for each material, with its regions.
assert.equal(
  skippedWords([hatch('concrete-regular', 3)]),
  'Hatch left out, too dense at this scale: concrete-regular (3 regions).',
);
assert.equal(
  skippedWords([element('W-1'), hatch('concrete-regular', 1), hatch('brick-common', 2)]),
  'Not drawn: W-1. Hatch left out, too dense at this scale: concrete-regular (1 region), brick-common (2 regions).',
);
console.log('check_skipped_words: ok');
