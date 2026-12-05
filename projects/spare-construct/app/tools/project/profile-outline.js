// Tool: a person's own outline, drawn in the Profiles dialog.

import { C, say } from '../../core/state.js';
import { renderManage } from '../../core/dialogs.js';
import { canEdit, manage } from '../../core/problems.js';
import { listed, sizeEditors } from './profiles.js';

// --- A profile's corners, drawn on a sheet (Manage, Profiles) ---
// A profile whose kind has a size that holds corners (a person's own outline: construct-profiles'
// FORMAT.md) is drawn here, on a square sheet in the Profiles dialog: `u` across and `v` up the
// page, the origin at the sheet's middle. A click on the sheet puts a corner there, after the
// corner picked (the last, to begin with); a corner is dragged to move it and picked by a click;
// each corner also has two fields, for where it is exactly, and a button that takes it out. The
// sheet is 100 mm to 4 m across, as chosen or as the outline needs, and a click or a drag lands on
// a hundredth of the sheet (1 mm on the smallest). The outline is always drawn closed, from its
// last corner back to its first.
//
// What is drawn is a draft, kept in the dialog until it is sent: with the new profile's other
// fields by Make profile (`profile.create`), or for a listed profile by Set outline
// (`profile.change`, the profile's shape as the server listed it with these corners). The page
// checks nothing of an outline: too few corners, edges that cross, a corner off the grid or too
// far out are the server's refusals, in its words in the profile's own part (under the form, for
// a new one). The server keeps an outline about the middle of its box and turning anticlockwise
// (construct-profiles' `own` kind), so a profile is listed, and drawn here again, moved so its
// box's middle is the sheet's and, if it was drawn clockwise, with its corners in the other order,
// from the last drawn.
//
// A corner's place is typed in millimetres (`12.5 mm` or `12.5`), as the sheet draws it (metric
// first); the server reads the text sent, exactly. An outline is one ring, with no hole, as
// construct-profiles keeps a person's own.

const SHEETS = [100, 200, 500, 1000, 2000, 4000]; // how far across a sheet may be, in millimetres
const NEW = ''; // the key of the new profile form's draft; a listed profile's is its ID

const mm = (text) => parseFloat(text);
const sheetWords = (sheet) => (sheet < 1000 ? `${sheet} mm` : `${sheet / 1000} m`);

/**
 * The draft of the outline under `key`: the corners as the server listed them (none for a new
 * profile) until the person changes one, then theirs until it is sent or drawn again as listed.
 */
function draftOf(m, key, corners) {
  const drafts = (m.form.outlines ??= {});
  const from = JSON.stringify(corners);
  const draft = drafts[key];
  if (!draft || (!draft.changed && draft.from !== from)) {
    drafts[key] = { from, corners: corners.map(([u, v]) => [u, v]), picked: null, sheet: null, changed: false };
  }
  return drafts[key];
}
const draftAt = (key) => C.manage?.form?.outlines?.[key] ?? null;

/** How far across the sheet is: as chosen, else the smallest that holds every corner with room. */
function sheetOf(draft) {
  if (draft.sheet) return draft.sheet;
  const reach = Math.max(0, ...draft.corners.flat().map((text) => Math.abs(mm(text)) || 0));
  return SHEETS.find((sheet) => sheet >= reach * 2.5) ?? SHEETS.at(-1);
}

/** The sheet: its grid, the outline closed, and a handle on each corner with its number. */
function sheetHtml(key, draft, off) {
  const sheet = sheetOf(draft);
  const half = sheet / 2;
  const tenth = sheet / 10;
  let grid = '';
  for (let at = -half + tenth; at < half; at += tenth) grid += `M${at} ${-half}V${half}M${-half} ${at}H${half}`;
  const at = draft.corners.map(([u, v]) => [mm(u), -mm(v)]);
  let html = `<svg class="profile-sheet${off ? ' off' : ''}" data-outline-sheet="${esc(key)}" data-sheet="${sheet}" viewBox="${-half} ${-half} ${sheet} ${sheet}" role="img" aria-label="The outline, drawn on a sheet ${sheetWords(sheet)} across">`;
  html += `<path class="sheet-grid" d="${grid}"/><path class="sheet-axes" d="M0 ${-half}V${half}M${-half} 0H${half}"/>`;
  if (at.length > 1) html += `<path class="sheet-outline" data-outline-path d="M${at.map(([x, y]) => `${x} ${y}`).join('L')}Z"/>`;
  at.forEach(([x, y], i) => {
    html += `<circle class="sheet-corner${draft.picked === i ? ' sel' : ''}" data-outline-corner="${i}" cx="${x}" cy="${y}" r="${sheet / 50}"/>`;
    html += `<text class="sheet-number" x="${x + sheet / 40}" y="${y - sheet / 40}" font-size="${sheet / 22}">${i + 1}</text>`;
  });
  return `${html}</svg>`;
}

/** The draft's own part of the dialog: its sheet, how far across that is, and a row for each corner. */
function editor(m, key, draft, off, buttons) {
  const k = esc(key);
  const sheet = sheetOf(draft);
  const sheets = SHEETS.map((s) => `<option value="${s}"${s === sheet ? ' selected' : ''}>${sheetWords(s)} across</option>`);
  let html = `<div class="profile-outline" data-outline="${k}"><div class="profile-sheet-box">${sheetHtml(key, draft, off)}`;
  html += `<label class="fld"><span>The sheet</span><select class="inp" data-chg="stackoutlinesheet" data-a="${k}" data-key="outline-sheet:${k}" aria-label="How far across the sheet is">${sheets.join('')}</select></label></div>`;
  html += '<div class="profile-corners">';
  html += `<p class="small muted">${off ? 'Its corners, in order.' : 'Click the sheet to put a corner after the one picked; drag a corner to move it. The outline closes from its last corner to its first.'}</p>`;
  html += `<table class="props" data-outline-corners="${draft.corners.length}">`;
  draft.corners.forEach(([u, v], i) => {
    const field = (axis, text) =>
      `<input class="inp" data-chg="stackoutlinecorner" data-a="${k}" data-i="${i}" data-axis="${axis}" data-key="outline-${axis}:${k}:${i}" value="${esc(text)}" aria-label="Corner ${i + 1}: ${axis === 'u' ? 'across' : 'up'}"${off}>`;
    const pick = `<button class="btn sm${draft.picked === i ? ' pri' : ''}" data-act="stackoutlinepick" data-a="${k}" data-i="${i}" data-key="outline-pick:${k}:${i}" aria-label="Pick corner ${i + 1}" aria-pressed="${draft.picked === i}"${off}>${i + 1}</button>`;
    const remove = `<button class="btn sm" data-act="stackoutlineremove" data-a="${k}" data-i="${i}" data-key="outline-remove:${k}:${i}" aria-label="Take out corner ${i + 1}"${off}>Take out</button>`;
    html += `<tr data-outline-row="${i}"${draft.picked === i ? ' class="sel"' : ''}><td>${pick}</td><td>${field('u', u)}</td><td>${field('v', v)}</td><td>${remove}</td></tr>`;
  });
  html += '</table>';
  html += `<div class="stack-line mt"><button class="btn sm" data-act="stackoutlineadd" data-a="${k}" data-key="outline-add:${k}"${off}>Add a corner</button>${buttons}</div>`;
  return `${html}</div></div>`;
}

/** A listed profile's corners: the editor on its draft, with Set outline once it differs from what is listed. */
function shown(m, profile, size, off) {
  const draft = draftOf(m, profile.id, profile.shape[size.name]);
  const id = esc(profile.id);
  const idle = draft.changed ? off : ' disabled';
  const buttons =
    `<button class="btn pri sm" data-act="stackoutlineset" data-a="${id}" data-size="${esc(size.name)}" data-key="outline-set:${id}"${idle}>Set outline</button>` +
    `<button class="btn sm" data-act="stackoutlineagain" data-a="${id}" data-key="outline-again:${id}"${idle}>As it is listed</button>`;
  return editor(m, profile.id, draft, off, buttons);
}

/** The new profile form's corners: the editor on a draft that starts with none. */
const drafted = (m, size, off) => editor(m, NEW, draftOf(m, NEW, []), off, '');

sizeEditors.set('corners', {
  shown,
  drafted,
  typed: (m) => draftOf(m, NEW, []).corners,
  made: (m) => {
    delete m.form.outlines?.[NEW];
  },
});

/** Marks the draft as the person's own and draws the dialog again. */
function changed(draft) {
  draft.changed = true;
  renderManage();
}

CHG.stackoutlinesheet = (select) => {
  const draft = draftAt(select.dataset.a);
  if (!draft) return;
  draft.sheet = Number(select.value);
  renderManage();
};
CHG.stackoutlinecorner = (input) => {
  const draft = draftAt(input.dataset.a);
  const corner = draft?.corners[Number(input.dataset.i)];
  if (!corner) return;
  const typed = /^(-?\d+(?:\.\d+)?)\s*(?:mm)?$/.exec(input.value.trim());
  if (!typed) {
    say('Type where the corner is in millimetres, such as 12.5 mm.');
    renderManage();
    return;
  }
  corner[input.dataset.axis === 'u' ? 0 : 1] = `${Number(typed[1])} mm`;
  changed(draft);
};
ACT.stackoutlinepick = (button) => {
  const draft = draftAt(button.dataset.a);
  if (!draft) return;
  const i = Number(button.dataset.i);
  draft.picked = draft.picked === i ? null : i;
  renderManage();
};
ACT.stackoutlineremove = (button) => {
  const draft = draftAt(button.dataset.a);
  if (!draft) return;
  draft.corners.splice(Number(button.dataset.i), 1);
  draft.picked = null;
  changed(draft);
};
/** Where a corner goes: after the one picked, else after the last. */
const placeAfter = (draft) => (draft.picked ?? draft.corners.length - 1) + 1;
ACT.stackoutlineadd = (button) => {
  const draft = draftAt(button.dataset.a);
  if (!draft) return;
  // Halfway along the edge that leaves the corner it follows; the origin while there is no edge.
  const at = placeAfter(draft);
  const [a, b] = [draft.corners[at - 1], draft.corners[at % Math.max(draft.corners.length, 1)]];
  const middle = (i) => (a && b ? `${(mm(a[i]) + mm(b[i])) / 2} mm` : '0 mm');
  draft.corners.splice(at, 0, [middle(0), middle(1)]);
  draft.picked = at;
  changed(draft);
};
ACT.stackoutlineagain = (button) => {
  const m = C.manage;
  delete m?.form?.outlines?.[button.dataset.a];
  renderManage();
};
ACT.stackoutlineset = (button) => {
  const draft = draftAt(button.dataset.a);
  const profile = draft && listed(button.dataset.a);
  if (!profile?.shape) return;
  const shape = { ...profile.shape, [button.dataset.size]: draft.corners };
  manage('profile.change', { profile: profile.id, shape }, 'profile-edit', () => {
    delete C.manage?.form?.outlines?.[profile.id];
  });
};

// A click on the sheet puts a corner; a press on a corner picks it, and moving while pressed moves it.
let moving = null; // { key, i } of the corner under the pointer while it is pressed
const sheetAt = (key) => document.querySelector(`#stack-manage svg[data-outline-sheet="${CSS.escape(key)}"]`);

/** Where on the sheet a pointer is, as a corner is typed: on a hundredth of the sheet. */
function pointOn(svg, event) {
  const box = svg.getBoundingClientRect();
  const sheet = Number(svg.dataset.sheet);
  const step = sheet / 100;
  const snap = (x) => `${Math.round(x / step) * step || 0} mm`;
  return [snap(((event.clientX - box.left) / box.width - 0.5) * sheet), snap((0.5 - (event.clientY - box.top) / box.height) * sheet)];
}

window.addEventListener('pointerdown', (event) => {
  const pressed = event.target.closest?.('#stack-manage svg[data-outline-sheet]');
  if (!pressed || event.button !== 0 || !canEdit()) return;
  const key = pressed.dataset.outlineSheet;
  if (!draftAt(key)) return;
  event.preventDefault(); // no text is selected, and the focus would stay where it is
  const handle = event.target.closest('[data-outline-corner]');
  // A field typed in and not entered is taken first (its change, on leaving it), as a click elsewhere would.
  if (document.activeElement?.closest?.('#stack-manage')) document.activeElement.blur();
  const draft = draftAt(key);
  const svg = sheetAt(key);
  if (!draft || !svg) return;
  draft.sheet ??= Number(svg.dataset.sheet); // the sheet stays as it is while it is drawn on
  if (handle) {
    moving = { key, i: Number(handle.dataset.outlineCorner) };
    draft.picked = moving.i;
    renderManage();
    return;
  }
  const at = placeAfter(draft);
  draft.corners.splice(at, 0, pointOn(svg, event));
  draft.picked = at;
  moving = { key, i: at };
  changed(draft);
});
window.addEventListener('pointermove', (event) => {
  if (!moving) return;
  const svg = sheetAt(moving.key);
  const draft = draftAt(moving.key);
  const corner = draft?.corners[moving.i];
  if (!svg || !corner) {
    moving = null;
    return;
  }
  const [u, v] = pointOn(svg, event);
  if (u === corner[0] && v === corner[1]) return;
  corner[0] = u;
  corner[1] = v;
  changed(draft);
});
const letGo = () => {
  moving = null;
};
window.addEventListener('pointerup', letGo);
window.addEventListener('pointercancel', letGo);
