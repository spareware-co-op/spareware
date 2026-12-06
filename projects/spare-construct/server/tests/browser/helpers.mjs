// The two-browser test's helpers, which every section shares: two_browsers.mjs runs the sections
// in one scope with every name exported here (parts.mjs). Cut from the one-file test's prelude by
// split.mjs; edit it here.
// Two real browsers on the real page: separate sign-ins, real mouse drags. Needs the stack running
// on a fresh seed; scripts/run-browser-test.sh sets that up.
//   STACK_URL    the server, default http://localhost:8080
//   BROWSER      a browser channel, msedge or chrome, or bundled for Playwright's own; default msedge
//   STACK_KILL   a command that kills the server the hard way
//   STACK_START  a command that starts it again
//   SHOTS        a folder for screenshots
//   STACK_GEOMETRY  kernel when the server runs on the geometry kernel, as the page must then too
import { execSync } from 'node:child_process';
import { chromium } from 'playwright-core';

const base = process.env.STACK_URL || 'http://localhost:8080';
const shots = process.env.SHOTS;
const channel = process.env.BROWSER || 'msedge';
const browser = await chromium.launch(channel === 'bundled' ? {} : { channel });

function pass(label) {
  console.log(`PASS  ${label}`);
}

function check(ok, label) {
  if (!ok) throw new Error(`FAILED: ${label}`);
  pass(label);
}

const slowable = [];

async function signIn(person, blocked) {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  if (blocked) await context.route(blocked, (route) => route.abort());
  const page = await context.newPage();
  // CPU_THROTTLE=4 makes every page four times slower, to bring out what a slow runner shows.
  // CPU_THROTTLE_LATE=10 does the same only once the 200 ms section is over, to reach what comes after.
  if (process.env.CPU_THROTTLE || process.env.CPU_THROTTLE_LATE) {
    const session = await context.newCDPSession(page);
    slowable.push(session);
    if (process.env.CPU_THROTTLE) await session.send('Emulation.setCPUThrottlingRate', { rate: Number(process.env.CPU_THROTTLE) });
  }
  page.on('pageerror', (e) => {
    console.error(`${person}'s page: ${e}`);
    process.exit(1);
  });
  await page.goto(`${base}/auth/login?hint=${person}@example.test`);
  await page.waitForSelector('html[data-stack="ready"]');
  await page.waitForSelector('#saved[data-state="live"]');
  return page;
}

// A drawn thing's box on screen. A redraw (after Escape, a claim, an edit, an undo or a redo)
// replaces the drawing, and boundingBox() is null while it is away, so wait until it is drawn
// again (a slow runner caught a wall away once, between Escape and the click on it, and a grid's
// bubble away once, just after a redo). Never read boundingBox() of anything in the drawing
// directly: go through here.
async function boxOf(drawn, what) {
  for (let tries = 0; tries < 20; tries += 1) {
    await drawn.waitFor({ state: 'visible' });
    const found = await drawn.boundingBox();
    if (found) return found;
  }
  throw new Error(`${what} never stayed drawn long enough to find its box`);
}
const box = (page, id) => boxOf(page.locator(`g.element[data-id="${id}"] .body`), id);
const position = (page, id) =>
  page
    .locator(`g.element[data-id="${id}"]`)
    .evaluate((g) => [Number(g.dataset.x), Number(g.dataset.y)]);

async function drag(page, id, dx, dy, steps = 25) {
  const from = await box(page, id);
  const x = from.x + from.width / 2;
  const y = from.y + from.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= steps; i += 1) {
    await page.mouse.move(x + (dx * i) / steps, y + (dy * i) / steps);
    await page.waitForTimeout(16);
  }
}

async function shot(page, name) {
  if (shots) await page.screenshot({ path: `${shots}/${name}.png` });
}

function stats(list) {
  const sorted = [...list].sort((a, b) => a - b);
  const at = (share) => sorted[Math.floor((sorted.length - 1) * share)];
  return `${sorted.length} edits, median ${at(0.5)} ms, 95% ${at(0.95)} ms, worst ${sorted.at(-1)} ms`;
}

export { execSync, chromium, base, shots, channel, browser, pass, check, slowable, signIn, boxOf, box, position, drag, shot, stats };
