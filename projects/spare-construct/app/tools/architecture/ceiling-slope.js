// Tool: a ceiling's slope arrow (piece A172, plan job 28.12; construct-standard 04, "Ceiling":
// otherwise as the floor). A selected ceiling's palette sets its slope as a floor's is set: the
// exposed face's two heights typed, then the arrow drawn in the plan by two clicks, its tail and its
// head (`ceiling.slope`); `ceiling.slope.clear` takes it off. The heights are the underside's, from
// the ceiling's own height, so a ceiling rising 300 mm to one side has 0 at the tail and 300 mm at
// the head. The page checks nothing and works out no geometry: the plan draws the arrow from the
// ceiling's record, 3D draws what the server built, the highest and lowest points are the server's
// read-only rows, and a refusal (a corner off the grid, a slope on a shape-edited ceiling) is the
// server's reason under the part. A sloped ceiling's room is refused by the server, by name.
//
// The ceiling tool's palette asks for the part (`late.ceilingSlopeHtml`), as it asks for the shape
// edits' (ceiling-shape.js).

import { provide } from '../../core/late.js';
import { register } from '../../core/registry.js';
import { C, inThisPlan } from '../../core/state.js';
import { nearestMm, storedMm } from '../../core/shapes.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, clearProblems, manage, problem } from '../../core/problems.js';
import { queueDraw, snap, toModel } from '../../core/plan.js';
import { isCeiling } from './ceiling.js';
import { ringPath } from './floor.js';

Object.assign(WORDS, { 'ceiling.slope': 'sloped', 'ceiling.slope.clear': 'took the slope off' });
Object.assign(STEP_WORDS, { 'ceiling.slope': 'a ceiling’s slope', 'ceiling.slope.clear': 'taking a ceiling’s slope off' });

/** Where a refusal of the slope shows, under the part. */
const WHERE = 'ceiling-slope';
/** The heights typed for the next arrow, kept while a person moves between ceilings. */
C.ceilingSlope = { atTail: '0 mm', atHead: '300 mm' };
// What the plan is waiting for: { ceiling, tail: [x, y] | null } between the arrow's two clicks.
const PICK = { now: null };
register.picking({ id: 'ceiling-slope', busy: (el) => PICK.now?.ceiling === el.id });

const mmPoint = (stored) => [nearestMm(stored[0]), nearestMm(stored[1])];

/** A ceiling's slope as its record holds it, or null. */
function slopeOf(e) {
  const slope = e.recipe?.args?.slope;
  if (!slope) return null;
  const at = (key) => (slope[key] === undefined ? null : `${storedMm(slope[key])} mm`);
  return { tail: mmPoint(slope.tail), head: mmPoint(slope.head), atTail: at('at_tail'), atHead: at('at_head') };
}

/** The slope part of a selected ceiling's palette. */
function slopeHtml(piece) {
  const e = piece.el;
  const slope = slopeOf(e);
  const editable = canEdit();
  const field = (key, label) => `<input class="inp" data-chg="stackceilingslopefield" data-a="${key}" data-key="ceiling-slope-${key}" value="${esc(C.ceilingSlope[key])}" aria-label="${esc(label)}">`;
  let html = '<span class="lbl">Slope</span><table class="props" data-ceiling-slope-part>';
  html += slope
    ? prow('Now', `<span class="mono" data-ceiling-slope-now>${esc(slope.atTail ?? '')} to ${esc(slope.atHead ?? '')}</span>`)
    : prow('Now', '<span class="faint" data-ceiling-slope-now>Flat</span>');
  if (editable) {
    html += prow('Height at tail', field('atTail', 'The underside’s height at the arrow’s tail, from the ceiling’s own height'));
    html += prow('Height at head', field('atHead', 'The underside’s height at the arrow’s head'));
  }
  html += '</table>';
  if (editable) {
    const waiting = PICK.now?.ceiling === e.id;
    const hint = waiting ? `<p class="pad small muted" data-ceiling-pick="${PICK.now.tail ? 'head' : 'tail'}">${PICK.now.tail ? 'Click where the arrow ends.' : 'Click where the arrow starts.'}</p>` : '';
    html += `${hint}<div class="pad"><button class="btn sm" data-act="stackceilingslopepick" data-key="ceiling-slope-pick">${waiting ? 'Stop drawing' : slope ? 'Draw it again' : 'Draw slope arrow'}</button>`;
    if (slope) html += ' <button class="btn sm" data-act="stackceilingslopeclear" data-key="ceiling-slope-clear">Clear slope</button>';
    html += '</div>';
  }
  return html + problem(WHERE);
}

CHG.stackceilingslopefield = (input) => {
  C.ceilingSlope[input.dataset.a] = input.value;
};
ACT.stackceilingslopepick = () => {
  const stopping = PICK.now?.ceiling === S.sel;
  PICK.now = stopping || !S.sel ? null : { ceiling: S.sel, tail: null };
  clearProblems(new RegExp(`^${WHERE}$`));
  refreshSide();
  queueDraw();
};
ACT.stackceilingslopeclear = () => {
  if (S.sel) manage('ceiling.slope.clear', { element: S.sel }, WHERE);
};

/** The arrow's two clicks: its tail, then its head, which sends the slope with the heights typed. */
function slopeClick(at) {
  const point = [snap(at.x), snap(at.y)];
  if (!PICK.now.tail) {
    PICK.now.tail = point;
    refreshSide();
    queueDraw();
    return;
  }
  const { tail, ceiling } = PICK.now;
  PICK.now = null;
  refreshSide();
  queueDraw();
  if (tail[0] === point[0] && tail[1] === point[1]) return;
  const slope = {
    tail: tail.map((v) => `${v} mm`),
    head: point.map((v) => `${v} mm`),
    at_tail: C.ceilingSlope.atTail,
    at_head: C.ceilingSlope.atHead,
  };
  manage('ceiling.slope', { element: ceiling, slope }, WHERE);
}

// Before the plan's own handlers, as the floor's slope clicks are.
document.addEventListener(
  'pointerdown',
  (event) => {
    if (!PICK.now || event.button !== 0 || S.screen !== 'plan' || !event.target.closest?.('#pv-canvas svg')) return;
    if (S.sel !== PICK.now.ceiling || !canEdit()) return;
    event.stopPropagation();
    slopeClick(toModel(event));
  },
  true,
);
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && PICK.now) {
    event.preventDefault(); // this Esc ends the pick alone: the ceiling stays chosen
    PICK.now = null;
    refreshSide();
    queueDraw();
  }
});

/** Each sloped ceiling's arrow in the plan, with its two heights, and the tail clicked while the head is awaited. */
function slopesInPlan(scale) {
  let svg = '';
  for (const piece of C.elements.values()) {
    const e = piece.el;
    const slope = isCeiling(e) && inThisPlan(e) ? slopeOf(e) : null;
    if (!slope) continue;
    const [[ax, ay], [bx, by]] = [slope.tail, slope.head];
    const length = Math.hypot(bx - ax, by - ay) || 1;
    const [ux, uy] = [(bx - ax) / length, (by - ay) / length];
    const side = (n, k) => [bx - ux * n + k * uy * n * 0.4, by - uy * n - k * ux * n * 0.4];
    const head = [[bx, by], side(250, -1), side(250, 1)];
    svg += `<g class="floor-slope" data-ceiling-slope="${esc(e.id)}"><line x1="${ax}" y1="${ay}" x2="${bx}" y2="${by}"/><path d="${ringPath(head)}"/>`;
    svg += `${TX(ax, ay - 120, scale, slope.atTail ?? '', 'tf', 220)}${TX(bx, by - 120, scale, slope.atHead ?? '', 'tf', 220)}</g>`;
  }
  const tail = PICK.now?.tail;
  if (tail) svg += `<circle class="apf floor-sketch" data-ceiling-slope-tail cx="${tail[0]}" cy="${tail[1]}" r="60"/>`;
  return svg;
}

register.layers({ id: 'ceiling-slope', order: 58, over: (scale) => slopesInPlan(scale) });

// What files loaded before this one use from it, bound once it has loaded.
provide({ get ceilingSlopeHtml() { return slopeHtml; } });
