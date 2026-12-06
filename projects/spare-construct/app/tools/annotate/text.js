// Tool: text notes (annotation): place, edit in place, style, wrap, leaders.

import { register } from '../../core/registry.js';
import { C, api, modelUrl, say } from '../../core/state.js';
import { STEPS_PER_MM, steps } from '../../core/shapes.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { refreshSide } from '../../core/parameters.js';
import { canEdit, manage, newId, problem } from '../../core/problems.js';
import { heldClaim, hint, queueDraw, toModel } from '../../core/plan.js';
import { typedLength } from '../architecture/grid.js';

// --- Text notes ---
// A text note (construct-text's FORMAT.md) belongs to one view: its lines, its anchor (the top left
// corner of its box, in the view's own coordinates), a wrap width on paper, an alignment, a list
// style, rotation, the text style it reads and its leaders. A style is its own record (name, font,
// size on paper, bold, italic, underline, colour, line spacing). Everything is made and changed by
// the `text.*` commands through the same log; nothing is worked out here.
//
// One layout, read by both: the server breaks every note into lines with the advances of the font
// it measured in (Roboto, loaded here from `/fonts/<Family>-<Face>.ttf` so the page draws in the
// very font that was measured), and `GET .../views/<view>/text` gives the lines, where each starts,
// how far it hangs in and where it sits down the box. The page draws exactly those lines and never
// breaks, measures or aligns a word. It asks again whenever the log changes, so an edit, a style
// change, a font change or a wall that moves (a leader that follows an element ends where the
// element is) always shows the server's current answer.
//
// Sizes are on paper. The view's scale (model millimetres to a paper millimetre) turns a note's
// paper sizes into the plan's coordinates when it is drawn, so a note keeps its size on paper
// when the view's scale changes, and a wrap width is a width on paper. This plan's y runs down the
// screen, so a note hangs down from its anchor on screen as it reads; the lines' own offsets are
// the server's. A leader's points are in the view's coordinates and are not scaled.
//
// The tool: the Text tool places a note by a click (the text is typed in place, then Ctrl+Enter or
// a click away puts it) or by dragging a box (its width is the note's wrap width, on paper). A
// picked note is dragged to move it, its text edited in place (double click, Enter, or the button),
// and its style, wrap width, alignment, list and rotation changed in the properties palette, with
// its leaders: "Add a leader" picks where the leader ends (an element there is followed, so the
// leader goes with it), and the end of a leader is dragged (let go over an element to follow it,
// over nothing to stand alone). A refusal is the server's reason, beside what caused it.

Object.assign(WORDS, {
  'text.style.create': 'made a text style',
  'text.style.set': 'changed a text style',
  'text.style.delete': 'deleted a text style',
  'text.note.create': 'wrote a text note',
  'text.note.text': 'changed the words of a text note',
  'text.note.move': 'moved a text note',
  'text.note.style': 'gave a text note a style',
  'text.note.layout': 'changed the layout of a text note',
  'text.note.delete': 'deleted a text note',
  'text.leader.add': 'added a leader to a text note',
  'text.leader.move': 'changed a leader of a text note',
  'text.leader.remove': 'took a leader from a text note',
});
Object.assign(STEP_WORDS, {
  'text.style.create': 'making a text style',
  'text.style.set': 'changing a text style',
  'text.style.delete': 'deleting a text style',
  'text.note.create': 'writing a text note',
  'text.note.text': 'changing the words of a text note',
  'text.note.move': 'moving a text note',
  'text.note.style': 'giving a text note a style',
  'text.note.layout': 'changing the layout of a text note',
  'text.note.delete': 'deleting a text note',
  'text.leader.add': 'adding a leader to a text note',
  'text.leader.move': 'changing a leader of a text note',
  'text.leader.remove': 'taking a leader from a text note',
});

DTOOLS.architecture.push(['text', 'Text', 'tag', 'Click where the note goes, or drag a box its width: type, then Ctrl+Enter or click away.']);
TOOLNAME.text = 'text note';

// wanted: the view whose notes these are; notes, styles, fonts: as the server listed them; style:
// the style new notes are written in ('' for the first); drag: a note, a box or a leader's end being
// dragged; edit: the text being typed in place; adding: the note whose leader's end is being picked;
// held: a moved note or leader end, drawn where it was put until a fetch that started after the
// server's answer comes back
const T = { wanted: null, notes: [], styles: [], fonts: [], applied: 0, fetches: 0, timer: null, style: '', drag: null, edit: null, adding: null, held: null };
C.text = T; // the browser test reads this

const DEFAULT_SIZE_MM = 2.5; // a new style's size on paper
const ARROW_MM = 2.5; // an arrowhead's length on paper
const FACES = [['Regular', 400, 'normal'], ['Bold', 700, 'normal'], ['Italic', 400, 'italic'], ['BoldItalic', 700, 'italic']];

const mm = (text) => steps(text) / STEPS_PER_MM;
const round2 = (v) => Math.round(v * 100) / 100;
const typed = (v) => `${round2(v)} mm`;
const degrees = (stored) => Number(String(stored).split(':').pop()) / 9_000_000;

const textKey = () => (C.model && C.openView ? `${C.model.id}/${C.openView}` : null);
/** A note of the open view, by its ID. */
const ownNote = (id) => (id && T.wanted === textKey() ? T.notes.find((n) => n.id === id) : undefined);
const styleOf = (note) => T.styles.find((style) => style.id === note.style);
/** Model millimetres to a paper millimetre: the open view's scale. */
const viewScale = () => C.views?.find((view) => view.id === C.openView)?.scale || 100;

/** The fonts the server measures in, as the page's own: one @font-face a face, once. */
function ensureFonts(names) {
  let sheet = document.getElementById('text-fonts');
  if (!sheet) {
    sheet = document.createElement('style');
    sheet.id = 'text-fonts';
    sheet.dataset.families = '';
    document.head.append(sheet);
  }
  const have = new Set(sheet.dataset.families.split('|').filter(Boolean));
  const added = names.filter((name) => !have.has(name));
  if (!added.length) return;
  for (const name of added) {
    have.add(name);
    for (const [file, weight, slant] of FACES) {
      sheet.append(`@font-face{font-family:'${name}';src:url('/fonts/${encodeURIComponent(name)}-${file}.ttf') format('truetype');font-weight:${weight};font-style:${slant};font-display:block}`);
    }
  }
  sheet.dataset.families = [...have].join('|');
  // Drawn again once the faces are in, so no note stays in a stand-in font.
  Promise.all(added.flatMap((name) => FACES.map(([, weight, slant]) => document.fonts.load(`${slant} ${weight} 16px '${name}'`)))).then(queueDraw, queueDraw);
}

function forgetText() {
  Object.assign(T, { wanted: null, notes: [], styles: [], drag: null, adding: null, held: null });
  closeEditor(false);
  clearTimeout(T.timer);
}

/** An entry of the log arrived: what a note reads (its style, an element its leader follows) may have changed. */
function textChanged(entry) {
  if (!textKey() || entry.target !== C.model?.id) return;
  clearTimeout(T.timer);
  T.timer = setTimeout(loadText, 120);
}

/** Asks the server for the open view's notes, laid out at the log's head, and the model's styles. */
async function loadText() {
  const key = textKey();
  if (!key) return;
  T.fetches += 1;
  const started = T.fetches;
  let answer;
  try {
    answer = await api(`${modelUrl(C.model.id)}/views/${encodeURIComponent(C.openView)}/text`);
  } catch (error) {
    if (error.status !== 404) console.warn(`The text notes couldn’t be read: ${error.message}`);
    answer = error.status === 404 ? { notes: [], styles: [], fonts: [] } : null;
    if (answer === null) T.error = error.message;
  }
  if (!answer || textKey() !== key || started < T.applied) return;
  T.applied = started;
  T.error = null;
  if (T.held?.settled && started > T.held.after) T.held = null;
  const known = new Set(T.notes.map((n) => n.id));
  T.notes = answer.notes;
  T.styles = answer.styles;
  T.fonts = answer.fonts ?? [];
  ensureFonts(T.fonts);
  if (S.sel && known.has(S.sel) && !T.notes.some((n) => n.id === S.sel)) {
    S.sel = null;
    renderRibbon();
  }
  refreshSide();
  queueDraw();
}

// --- Drawing ---

/** A leader's arrowhead at `at`, the line arriving from `from`, sized on paper. */
function arrowSvg(kind, from, at, K) {
  const run = Math.hypot(at[0] - from[0], at[1] - from[1]) || 1;
  const [ux, uy] = [(at[0] - from[0]) / run, (at[1] - from[1]) / run];
  const long = ARROW_MM * K;
  const half = long * 0.3;
  const [bx, by] = [at[0] - ux * long, at[1] - uy * long];
  const side = [-uy * half, ux * half];
  if (kind === 'filled') return PL([at, [bx + side[0], by + side[1]], [bx - side[0], by - side[1]]], 'note-head', true);
  if (kind === 'open') return PL([[bx + side[0], by + side[1]], at, [bx - side[0], by - side[1]]], 'ln hv note-leader');
  if (kind === 'dot') return `<circle class="note-head" cx="${n0(at[0])}" cy="${n0(at[1])}" r="${n0(half)}"/>`;
  if (kind === 'slash') return L([at[0] + side[0] - ux * half, at[1] + side[1] - uy * half], [at[0] - side[0] + ux * half, at[1] - side[1] + uy * half], 'ln hv note-leader');
  return '';
}

/** The point where a note's leader begins: the middle of the side of the box nearer where it ends. */
function leaderStart(note, toward) {
  const K = viewScale();
  const [ax, ay] = [mm(note.x), mm(note.y)];
  const laid = note.laid;
  const [w, h] = laid ? [K * mm(laid.width), K * mm(laid.height)] : [0, 0];
  return [toward[0] > ax + w / 2 ? ax + w : ax, ay + h / 2];
}

/** One note in the plan: the server's lines in the style's font, its leaders, and a band to pick it by. */
function noteSvg(n, K) {
  const style = styleOf(n);
  const laid = n.laid;
  if (!style || !laid) return '';
  const picked = S.sel === n.id;
  const dragged = T.drag?.kind === 'note' && T.drag.id === n.id ? T.drag : T.held?.kind === 'note' && T.held.id === n.id ? T.held : null;
  const [ax, ay] = dragged ? dragged.at : [mm(n.x), mm(n.y)];
  const size = mm(style.size) * K;
  const [w, h] = [K * mm(laid.width), K * mm(laid.height)];
  const turn = degrees(n.rotation);
  // geometricPrecision: the browser sets the words at the size given, in the font's own advances,
  // at every zoom, as the server measured them. Without it a browser lays a drawing's text out at
  // its size on the screen, and one that rounds each letter's advance to whole screen pixels there
  // (some do, on some systems) draws a line wider or narrower than the server's, the more so the
  // further out the plan is zoomed.
  const look =
    `font-family:'${style.font}';font-size:${n0(size)}px;font-weight:${style.bold ? 700 : 400};font-style:${style.italic ? 'italic' : 'normal'};` +
    `fill:rgb(${style.colour.join(',')});font-kerning:normal;font-variant-ligatures:none;white-space:pre;text-rendering:geometricPrecision` +
    (style.underline ? ';text-decoration:underline' : '');
  const claim = heldClaim(n.id);
  let g = '';
  if (picked) g += RC(ax - 60, ay - 60, w + 120, h + 120, 'halo');
  let inner = '';
  for (const [i, line] of laid.lines.entries()) {
    const x = ax + K * mm(line.x);
    const y = ay + K * mm(line.top);
    const row = `data-line="${i}" dominant-baseline="text-before-edge" style="${look}"`;
    if (line.marker) inner += `<text class="note-text" x="${n0(x)}" y="${n0(y)}" ${row}>${esc(line.marker)}</text>`;
    if (line.text) inner += `<text class="note-text" x="${n0(x + K * mm(line.indent))}" y="${n0(y)}" ${row}>${esc(line.text)}</text>`;
  }
  const spin = turn ? ` transform="rotate(${n0(-turn)} ${n0(ax)} ${n0(ay)})"` : '';
  g += `<g${spin}>${inner}<rect class="note-hit" x="${n0(ax)}" y="${n0(ay)}" width="${n0(w)}" height="${n0(h)}" fill="transparent" stroke="none" pointer-events="all"/></g>`;
  if (claim && claim.person !== C.me.person.id) g += TX(ax, ay - 160 * (K / 100), 1, `${esc(claim.name)} editing`, 'claimt', 260);
  const shown = (leader) => (T.drag?.kind === 'end' && T.drag.id === n.id && T.drag.leader === leader.number ? [...leader.points.slice(0, -1).map(pointOf), T.drag.at] : T.held?.kind === 'end' && T.held.id === n.id && T.held.leader === leader.number ? [...leader.points.slice(0, -1).map(pointOf), T.held.at] : leader.points.map(pointOf));
  for (const leader of n.leaders) {
    const points = shown(leader);
    const end = points.at(-1);
    // The line and its head take no pointer: they lie over the element they end on, which is picked through them.
    g += `<g pointer-events="none">${PL(points, 'ln hv note-leader')}${arrowSvg(leader.arrow, points.at(-2), end, K)}</g>`;
    if (picked) {
      g += `<circle class="note-end${leader.follows ? ' follows' : ''}" data-note="${esc(n.id)}" data-leader="${leader.number}" cx="${n0(end[0])}" cy="${n0(end[1])}" r="${n0(70 * (K / 100))}" style="fill:var(--accent,#2b6cb0);stroke:#fff;stroke-width:1px;cursor:move"/>`;
    }
  }
  const lines = laid.lines.map((line) => `${line.marker ? `${line.marker} ` : ''}${line.text}`).join('|');
  return (
    `<g class="note own${picked ? ' picked' : ''}" data-note="${esc(n.id)}" data-kind="text-note" data-x="${round2(ax)}" data-y="${round2(ay)}" ` +
    `data-lines="${esc(lines)}" data-line-count="${laid.lines.length}" data-width="${round2(w)}" data-height="${round2(h)}" data-style="${esc(n.style)}" data-leaders="${n.leaders.length}"` +
    `${picked ? ' data-picked="yes"' : ''}>${g}</g>`
  );
}

const pointOf = ([x, y]) => [mm(x), mm(y)];

/** Every note of the open view, and a box or a leader being drawn; the plan's drawing calls this. */
function notesSvg() {
  const key = textKey();
  if (T.wanted !== key) {
    Object.assign(T, { wanted: key, notes: [], drag: null, held: null, adding: null });
    closeEditor(false);
    if (key) loadText();
  }
  if (!key) return '';
  const K = viewScale();
  let svg = '';
  for (const n of T.notes) svg += noteSvg(n, K);
  if (T.drag?.kind === 'box') {
    const [x, y] = [Math.min(T.drag.start[0], T.drag.at[0]), Math.min(T.drag.start[1], T.drag.at[1])];
    svg += RC(x, y, Math.abs(T.drag.at[0] - T.drag.start[0]), Math.abs(T.drag.at[1] - T.drag.start[1]), 'ln fn dsh note-box');
  }
  return svg;
}

// --- Typing in place ---

/** The textarea over the plan where a note's words are typed; it lives outside the plan, which is drawn again often. */
function openEditor({ note, client, width, at }) {
  closeEditor(true);
  const style = (note && styleOf(note)) || T.styles.find((s) => s.id === T.style) || T.styles[0];
  const K = viewScale();
  const svg = $('#pv-canvas svg');
  // Screen pixels to a user unit of the plan, so the typed text is the size it will be drawn.
  const px = svg ? svg.getScreenCTM().a : 1;
  const area = document.createElement('textarea');
  area.id = 'note-edit';
  area.className = 'note-edit';
  area.setAttribute('aria-label', 'The words of the text note');
  area.value = note ? note.lines.join('\n') : '';
  const size = (style ? mm(style.size) : DEFAULT_SIZE_MM) * K * px;
  Object.assign(area.style, {
    position: 'fixed',
    left: `${client[0]}px`,
    top: `${client[1]}px`,
    width: `${Math.max(width ? width * K * px : 0, 160)}px`,
    minHeight: `${Math.max(size * 1.4, 28)}px`,
    zIndex: 50,
    fontFamily: `'${style?.font ?? T.fonts[0] ?? 'Roboto'}', sans-serif`,
    fontSize: `${Math.max(size, 12)}px`,
    lineHeight: 1.172,
    padding: '2px 4px',
    boxSizing: 'border-box',
    border: '1px solid var(--accent, #2b6cb0)',
    background: 'var(--surface, #fff)',
    color: 'var(--text, #111)',
    resize: 'both',
  });
  area.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      event.stopPropagation();
      closeEditor(false);
    } else if (event.key === 'Enter' && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      closeEditor(true);
    }
  });
  area.addEventListener('blur', () => closeEditor(true));
  T.edit = { area, note: note?.id ?? null, at, width: width ?? null };
  document.body.append(area);
  area.focus();
  if (note) area.select();
}

/** Puts the typed words away: a new note is written, an old one's words are changed, nothing typed is nothing done. */
function closeEditor(commit) {
  const open = T.edit;
  if (!open) return;
  T.edit = null;
  const text = open.area.value.replace(/\s+$/, '');
  open.area.remove();
  if (!commit || !text.trim() || !canEdit()) return;
  if (open.note) {
    const note = ownNote(open.note);
    if (note && text !== note.lines.join('\n')) manage('text.note.text', { note: open.note, text }, `note:${open.note}`);
  } else {
    createNote(text, open.at, open.width);
  }
}

/** Writes a note: the style it reads is made first when the model has none. */
function createNote(text, at, width) {
  const note = newId('TN');
  const style = T.styles.find((s) => s.id === T.style)?.id ?? T.styles[0]?.id;
  const make = (styleId) => {
    const args = { note, view: C.openView, style: styleId, text, x: typed(at[0]), y: typed(at[1]) };
    if (width) args.width = typed(width);
    manage('text.note.create', args, 'text-new', () => {
      T.style = styleId;
      // The note is put down: the tool lets go, and the note is the selection.
      S.tool = 'select';
      select(note);
    });
  };
  if (style) {
    make(style);
    return;
  }
  const made = newId('TS');
  manage('text.style.create', { style: made, name: 'General', font: T.fonts[0] ?? 'Roboto', size: String(DEFAULT_SIZE_MM) }, 'text-new', () => make(made));
}

// --- The pointer ---

/** The element under a pointer, if it is one a leader may follow. */
const elementAt = (event) => document.elementFromPoint(event.clientX, event.clientY)?.closest?.('g.element[data-id]')?.dataset.id ?? null;

function startBox(event) {
  if (!canEdit()) {
    say('Open a model in your team’s WIP to add to it.');
    return;
  }
  if (!C.openView) {
    say('Open a plan view in the project browser first: a text note belongs to one view.');
    return;
  }
  const at = toModel(event);
  T.drag = { kind: 'box', start: [at.x, at.y], at: [at.x, at.y], client: [event.clientX, event.clientY] };
  $('#hint').innerHTML = hint();
  queueDraw();
}

function pickNote(id, event) {
  if (S.sel !== id) select(id);
  const n = ownNote(id);
  if (!canEdit() || !n) return;
  const at = toModel(event);
  T.held = null;
  T.drag = { kind: 'note', id, from: [mm(n.x), mm(n.y)], at: [mm(n.x), mm(n.y)], grab: [at.x - mm(n.x), at.y - mm(n.y)], moved: false };
}

/** The pointer is let go: a box is a note to type, a note is moved, a leader's end is put down. */
function letGo(event) {
  const drag = T.drag;
  if (!drag) return;
  T.drag = null;
  if (drag.kind === 'box') {
    const [dx, dy] = [event.clientX - drag.client[0], event.clientY - drag.client[1]];
    const boxed = Math.abs(dx) > 8 && Math.abs(dy) > 8;
    const at = toModel(event);
    const K = viewScale();
    const left = Math.min(drag.start[0], at.x);
    const top = Math.min(drag.start[1], at.y);
    openEditor({
      client: [Math.min(drag.client[0], event.clientX), Math.min(drag.client[1], event.clientY)],
      width: boxed ? round2(Math.abs(at.x - drag.start[0]) / K) : null,
      at: boxed ? [left, top] : [drag.start[0], drag.start[1]],
    });
    queueDraw();
    return;
  }
  if (drag.kind === 'note') {
    if (drag.moved && (drag.at[0] !== drag.from[0] || drag.at[1] !== drag.from[1])) {
      T.held = { kind: 'note', id: drag.id, at: drag.at, settled: false, after: 0 };
      manage('text.note.move', { note: drag.id, x: typed(drag.at[0]), y: typed(drag.at[1]) }, `note:${drag.id}`, () => settle());
    }
    queueDraw();
    return;
  }
  if (drag.kind === 'end') {
    const n = ownNote(drag.id);
    const leader = n?.leaders.find((l) => l.number === drag.leader);
    if (!n || !leader) return;
    const element = elementAt(event);
    const points = [...leader.points.slice(0, -1), [typed(drag.at[0]), typed(drag.at[1])]];
    T.held = { kind: 'end', id: drag.id, leader: drag.leader, at: drag.at, settled: false, after: 0 };
    manage('text.leader.move', { note: drag.id, leader: drag.leader, points, element }, `note:${drag.id}`, () => settle());
    queueDraw();
  }
}

/** The server answered a move: what was drawn ahead of it is dropped once a fetch that started after it has come. */
function settle() {
  if (!T.held) return;
  T.held.settled = true;
  T.held.after = T.fetches;
  textChanged({ target: C.model?.id });
  // A refusal answers nothing here: what was drawn ahead of it goes after a moment.
  setTimeout(() => {
    if (T.held?.settled) {
      T.held = null;
      queueDraw();
    }
  }, 3000);
}

/** A click while a leader's end is being picked: the leader is added from the note to there. */
function addLeaderAt(event) {
  const id = T.adding;
  T.adding = null;
  const n = ownNote(id);
  if (!n || !canEdit()) return;
  const at = toModel(event);
  const end = [at.x, at.y];
  const start = leaderStart(n, end);
  const args = { note: id, points: [[typed(start[0]), typed(start[1])], [typed(end[0]), typed(end[1])]] };
  const element = elementAt(event);
  if (element && element !== id) args.element = element;
  manage('text.leader.add', args, `note:${id}`);
  $('#hint').innerHTML = hint();
  refreshSide();
}

/** A press in the plan while the Text tool is in use (its `press`, register.tools): a leader's end
 *  being picked comes first, as it does with any tool, else the corner of a new note's box. */
function textPress(event) {
  if (T.adding) addLeaderAt(event);
  else startBox(event);
}

// In the plan, before the elements' own handlers: a leader's end being picked, a leader's end taken
// up, and a note picked. The Text tool's own presses are its `press` (register.tools, below).
document.addEventListener(
  'pointerdown',
  (event) => {
    if (event.button !== 0 || S.screen !== 'plan' || !event.target.closest?.('#pv-canvas svg')) return;
    if (T.adding) {
      event.stopPropagation();
      addLeaderAt(event);
      return;
    }
    if (S.tool !== 'select') return;
    const end = event.target.closest('circle.note-end');
    if (end && canEdit()) {
      event.stopPropagation();
      const at = toModel(event);
      T.held = null;
      T.drag = { kind: 'end', id: end.dataset.note, leader: Number(end.dataset.leader), at: [at.x, at.y] };
      return;
    }
    const hit = event.target.closest('g.note.own');
    if (!hit) return;
    event.stopPropagation();
    pickNote(hit.dataset.note, event);
  },
  true,
);
window.addEventListener('pointermove', (event) => {
  const drag = T.drag;
  if (!drag || !$('#pv-canvas svg')) return;
  const at = toModel(event);
  if (drag.kind === 'note') {
    drag.at = [Math.round(at.x - drag.grab[0]), Math.round(at.y - drag.grab[1])];
    drag.moved = drag.moved || Math.hypot(drag.at[0] - drag.from[0], drag.at[1] - drag.from[1]) > 2;
  } else {
    drag.at = [at.x, at.y];
  }
  queueDraw();
});
window.addEventListener('pointerup', letGo);
window.addEventListener('pointercancel', () => {
  T.drag = null;
  queueDraw();
});
document.addEventListener(
  'dblclick',
  (event) => {
    if (S.tool !== 'select' || !canEdit()) return;
    const hit = event.target.closest?.('g.note.own');
    const n = hit && ownNote(hit.dataset.note);
    if (!n) return;
    event.stopPropagation();
    editNote(n, hit.getBoundingClientRect());
  },
  true,
);
document.addEventListener('keydown', (event) => {
  if (event.target.closest?.('input,textarea,select')) return;
  if (event.key === 'Escape' && (T.adding || T.drag)) {
    event.preventDefault(); // this Esc ends the placing or the drag alone
    T.adding = null;
    T.drag = null;
    $('#hint').innerHTML = hint();
    queueDraw();
    refreshSide();
  } else if (event.key === 'Enter' && canEdit() && ownNote(S.sel) && S.screen === 'plan') {
    const group = $(`#pv-canvas g.note.own[data-note="${S.sel}"]`);
    if (group) {
      event.preventDefault();
      editNote(ownNote(S.sel), group.getBoundingClientRect());
    }
  }
});

function editNote(n, rect) {
  openEditor({ note: n, client: [rect.left, rect.top], width: n.width ? mm(n.width) : null, at: [mm(n.x), mm(n.y)] });
}

// --- The side panel ---

const hex2 = (n) => n.toString(16).padStart(2, '0');
const colourHex = (rgb) => `#${rgb.map(hex2).join('')}`;
const hexColour = (text) => [1, 3, 5].map((i) => parseInt(text.slice(i, i + 2), 16));

/** A select of the model's text styles, the current one chosen. */
function styleSelect(key, change, current, label) {
  const options = T.styles
    .map((style) => `<option value="${esc(style.id)}"${style.id === current ? ' selected' : ''}>${esc(style.name)}</option>`)
    .join('');
  return `<select class="inp" data-chg="${change}" data-key="${key}" aria-label="${esc(label)}">${options}</select>`;
}

/** What the properties palette shows while the Text tool is in hand. */
function textToolHtml() {
  let html = typeSel('tag', 'Text', '<b>New text note</b>');
  if (!C.openView) return `${html}<p class="pad small faint" data-text-tool="no-view">Open a plan view in the project browser first: a text note belongs to one view.</p>`;
  html += '<table class="props">';
  if (T.styles.length) html += prow('Style', styleSelect('text-tool-style', 'stacktexttoolstyle', T.style || T.styles[0].id, 'Style of new text notes'));
  else html += prow('Style', 'General, Roboto, made with the first note');
  html += '</table>';
  html += '<p class="pad small muted">Click where the note goes, or drag a box the width its lines wrap at, then type. Ctrl+Enter, or a click away, puts the note down; Esc leaves it.</p>';
  return html + problem('text-new');
}

CHG.stacktexttoolstyle = (select) => {
  T.style = select.value;
  refreshSide();
};

const ALIGNS = [['left', 'Left'], ['centre', 'Centre'], ['right', 'Right']];
const LISTS = [['none', 'None'], ['bullet', 'Bullets'], ['number', 'Numbers']];
const ARROWS = [['none', 'No head'], ['open', 'Open'], ['filled', 'Filled'], ['dot', 'Dot'], ['slash', 'Slash']];

const choices = (list, current) => list.map(([value, label]) => `<option value="${value}"${value === current ? ' selected' : ''}>${label}</option>`).join('');

/** What the properties palette shows of a selected note. */
function noteProperties(n) {
  const style = styleOf(n);
  const claim = heldClaim(n.id);
  const edit = canEdit();
  const off = edit ? '' : ' disabled';
  let html = typeSel('tag', 'Text note', `<b>${esc(n.lines[0] ?? '')}</b>`);
  html += '<table class="props">';
  html += prow('Text', `<span class="mono" data-note-text>${esc(n.lines.join(' / '))}</span>${edit ? ' <button class="btn sm" data-act="stacktextedit" data-key="note-edit">Edit</button>' : ''}`);
  html += prow('Style', edit && T.styles.length ? styleSelect('note-style', 'stacktextstyle', n.style, 'Style of the note') : esc(style?.name ?? n.style));
  html += prow('Wrap width on paper', `<input class="inp" data-chg="stacktextwidth" data-key="note-width" value="${n.width ? esc(typedLength(n.width).replace(/ mm$/, '')) : ''}" placeholder="No wrapping" aria-label="Wrap width on paper, in millimetres"${off}>`);
  html += prow('Alignment', `<select class="inp" data-chg="stacktextalign" data-key="note-align" aria-label="Alignment"${off}>${choices(ALIGNS, n.align)}</select>`);
  html += prow('List', `<select class="inp" data-chg="stacktextlist" data-key="note-list" aria-label="List"${off}>${choices(LISTS, n.list)}</select>`);
  html += prow('Rotation', `<input class="inp" data-chg="stacktextrotation" data-key="note-rotation" value="${round2(degrees(n.rotation))}" aria-label="Rotation, in degrees"${off}>`);
  html += prow('Anchor', `<span class="mono">${esc(typedLength(n.x))}, ${esc(typedLength(n.y))}</span>`);
  if (n.laid) html += prow('Lines', `<span data-note-lines>${n.laid.lines.length}</span>`);
  const leaders = n.leaders.map((leader) => {
    const follows = leader.element ? ` <span class="small faint" data-leader-follows="${leader.number}">${leader.follows ? 'follows' : 'was on'} ${esc(leader.element)}</span>` : '';
    const remove = edit ? ` <button class="btn sm" data-act="stacktextleaderremove" data-a="${leader.number}" data-key="leader-remove:${leader.number}" aria-label="Take out leader ${leader.number}">Remove</button>` : '';
    const head = `<select class="inp" data-chg="stacktextleaderarrow" data-a="${leader.number}" data-key="leader-arrow:${leader.number}" aria-label="Arrowhead of leader ${leader.number}"${off}>${choices(ARROWS, leader.arrow)}</select>`;
    return `<li data-note-leader="${leader.number}">${head}${follows}${remove}</li>`;
  });
  html += prow('Leaders', leaders.length ? `<ol class="pad" data-note-leaders>${leaders.join('')}</ol>` : 'None');
  html += prow('Claimed by', claim ? esc(claim.name) : 'Nobody');
  html += '</table>';
  if (edit) {
    html += `<div class="pad"><button class="btn sm" data-act="stacktextleaderadd" data-key="leader-add">${T.adding === n.id ? 'Click where it ends…' : 'Add a leader'}</button></div>`;
  }
  if (style) html += styleHtml(style, edit);
  if (edit) html += '<p class="pad small faint">Drag a note to move it, double-click to type in it. Drag the dot at the end of a leader to move it; let go over an element to follow it. Delete removes the note.</p>';
  if (T.error) html += `<div class="note bad small" role="alert" data-problem="text-read">${esc(T.error)}</div>`;
  return html + problem(`note:${n.id}`);
}

/** The style a note reads, for changing: every note that reads it reads the change. */
function styleHtml(style, edit) {
  const off = edit ? '' : ' disabled';
  const fonts = (T.fonts.length ? T.fonts : [style.font]).map((name) => `<option${name === style.font ? ' selected' : ''}>${esc(name)}</option>`).join('');
  let html = `<span class="lbl" data-text-style="${esc(style.id)}">Style: ${esc(style.name)} (${style.notes} note${style.notes === 1 ? '' : 's'})</span><table class="props">`;
  html += prow('Name', `<input class="inp" data-chg="stacktextstyleset" data-field="name" data-key="style-name:${esc(style.id)}" value="${esc(style.name)}" aria-label="Name of the style"${off}>`);
  html += prow('Font', `<select class="inp" data-chg="stacktextstyleset" data-field="font" data-key="style-font:${esc(style.id)}" aria-label="Font"${off}>${fonts}</select>`);
  html += prow('Size on paper', `<input class="inp" data-chg="stacktextstyleset" data-field="size" data-key="style-size:${esc(style.id)}" value="${esc(typedLength(style.size).replace(/ mm$/, ''))}" aria-label="Size on paper, in millimetres"${off}>`);
  const flag = (field, on, label) => `<label class="small"><input type="checkbox" data-chg="stacktextstyleset" data-field="${field}" data-key="style-${field}:${esc(style.id)}"${on ? ' checked' : ''}${off}> ${label}</label>`;
  html += prow('Weight and slant', `${flag('bold', style.bold, 'Bold')} ${flag('italic', style.italic, 'Italic')} ${flag('underline', style.underline, 'Underline')}`);
  html += prow('Line spacing', `<input class="inp" data-chg="stacktextstyleset" data-field="spacing" data-key="style-spacing:${esc(style.id)}" value="${style.spacing}" aria-label="Line spacing, in percent"${off}> %`);
  html += prow('Colour', `<input type="color" data-chg="stacktextstyleset" data-field="colour" data-key="style-colour:${esc(style.id)}" value="${colourHex(style.colour)}" aria-label="Colour"${off}>`);
  html += '</table>';
  if (edit) html += `<div class="pad"><input class="inp" data-chg="stacktextnewstyle" data-key="style-new" placeholder="A new style from this one" aria-label="Name of a new style made from this one"></div>`;
  return html + problem(`style:${style.id}`);
}

const noteOfSelection = () => (canEdit() ? ownNote(S.sel) : undefined);

ACT.stacktextedit = () => {
  const n = noteOfSelection();
  const group = n && $(`#pv-canvas g.note.own[data-note="${n.id}"]`);
  if (group) editNote(n, group.getBoundingClientRect());
};
ACT.stacktextleaderadd = () => {
  const n = noteOfSelection();
  if (!n) return;
  T.adding = T.adding === n.id ? null : n.id;
  $('#hint').innerHTML = hint();
  refreshSide();
};
ACT.stacktextleaderremove = (button) => {
  const n = noteOfSelection();
  if (n) manage('text.leader.remove', { note: n.id, leader: Number(button.dataset.a) }, `note:${n.id}`);
};
CHG.stacktextleaderarrow = (select) => {
  const n = noteOfSelection();
  if (n) manage('text.leader.move', { note: n.id, leader: Number(select.dataset.a), arrow: select.value }, `note:${n.id}`);
};
CHG.stacktextstyle = (select) => {
  const n = noteOfSelection();
  if (n) manage('text.note.style', { note: n.id, style: select.value }, `note:${n.id}`);
};
CHG.stacktextwidth = (input) => {
  const n = noteOfSelection();
  if (!n) return;
  const value = input.value.trim();
  manage('text.note.layout', { note: n.id, width: value ? value : null }, `note:${n.id}`);
};
CHG.stacktextalign = (select) => {
  const n = noteOfSelection();
  if (n) manage('text.note.layout', { note: n.id, align: select.value }, `note:${n.id}`);
};
CHG.stacktextlist = (select) => {
  const n = noteOfSelection();
  if (n) manage('text.note.layout', { note: n.id, list: select.value }, `note:${n.id}`);
};
CHG.stacktextrotation = (input) => {
  const n = noteOfSelection();
  if (n) manage('text.note.layout', { note: n.id, rotation: input.value }, `note:${n.id}`);
};
CHG.stacktextstyleset = (control) => {
  if (!canEdit()) return;
  const id = control.dataset.key.split(':').slice(1).join(':');
  const field = control.dataset.field;
  let value = control.type === 'checkbox' ? control.checked : control.value;
  if (field === 'colour') value = hexColour(value);
  if (field === 'spacing') value = Number(value);
  manage('text.style.set', { style: id, [field]: value }, `style:${id}`);
};
CHG.stacktextnewstyle = (input) => {
  const n = noteOfSelection();
  const style = n && styleOf(n);
  if (!style || !input.value) return;
  const made = newId('TS');
  manage(
    'text.style.create',
    { style: made, name: input.value, font: style.font, size: typedLength(style.size).replace(/ mm$/, ''), bold: style.bold, italic: style.italic, underline: style.underline, colour: style.colour, spacing: style.spacing },
    `style:${style.id}`,
    () => manage('text.note.style', { note: n.id, style: made }, `note:${n.id}`),
  );
};

const deleteBelow = ACT.stackdelete;
ACT.stackdelete = () => {
  const n = ownNote(S.sel);
  if (!n) {
    deleteBelow();
    return;
  }
  if (!canEdit()) return;
  manage('text.note.delete', { note: n.id }, `note:${n.id}`);
  S.sel = null;
  refresh();
};

/** The line under the ribbon while the tool, or a leader's end, is in use. */
function textHint() {
  if (!C.openView) return '<b>Text:</b> open a plan view in the project browser first: a text note belongs to one view.';
  if (T.adding) return '<b>Leader:</b> click where it ends; an element there is followed. Esc to stop.';
  return '<b>Text:</b> click where the note goes, or drag a box for its wrap width, then type. Ctrl+Enter puts it down. Esc to stop.';
}

/** The ribbon: the Text tool on the Annotate tab, and Delete for a selected note. */
function textRibbon(config) {
  const annotate = config.tabs?.find((tab) => tab.id === 'ann');
  if (annotate && !annotate.panels.some((panel) => panel.label === 'Text')) {
    annotate.panels.splice(1, 0, { label: 'Text', items: [DT_('architecture', 'text')] });
  }
  const n = ownNote(S.sel);
  if (!n || !canEdit() || S.screen !== 'plan') return;
  config.contextual?.push({
    id: 'sel',
    key: `sel:${S.sel}`,
    group: 'Modify',
    label: 'Text',
    panels: [
      { label: 'Text', items: [{ label: 'Edit', icon: 'tag', act: 'stacktextedit' }, { label: 'Delete', icon: 'del', act: 'stackdelete', kbd: 'Delete' }] },
      { label: 'Selection', items: [{ label: 'Deselect', icon: 'x', act: 'deselect' }] },
    ],
  });
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.tools({ id: 'text', discipline: 'architecture', order: 65, press: textPress });
register.ribbons({ id: 'text', order: 60, ribbon: (config) => textRibbon(config) });
register.hints({ id: 'text', order: 22, hint: () => (S.tool === 'text' || T.adding ? textHint() : undefined) });
register.palettes({ id: 'text', order: 95, palette: () => (S.tool === 'text' && canEdit() ? textToolHtml() : undefined) });
register.selections({ id: 'text', order: 20, selection: (id) => (ownNote(id) ? noteProperties(ownNote(id)) : undefined) });
register.layers({ id: 'text-notes', order: 45, over: () => notesSvg() });
register.picks({ id: 'text', order: 45, pick: 'g.note.own', key: 'note' });
register.models({ id: 'text', order: 75, forget: () => forgetText() });
register.logs({ id: 'text', order: 75, entry: (entry) => textChanged(entry) });
