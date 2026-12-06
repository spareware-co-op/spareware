// Tool: a person's own outline, drawn in the Profiles dialog.

import { C, api, modelUrl } from '../../core/state.js';
import { renderManage } from '../../core/dialogs.js';
import { canEdit, manage } from '../../core/problems.js';
import { listed, sizeEditors } from './profiles.js';

// --- A profile's corners, drawn on a sheet (Manage, Profiles) ---
// A profile whose kind has a size that holds corners (a person's own outline: construct-profiles'
// FORMAT.md) is drawn here, on a square sheet in the Profiles dialog: `u` across and `v` up the
// page, the origin at the sheet's middle. A click on the sheet puts a corner there, after the
// corner picked (the last, to begin with); a corner is dragged to move it and picked by a click;
// each corner also has two fields, for where it is exactly, and a button that takes it out. The
// sheet is 100 mm to 4 m across, as chosen, zoomed (its buttons, or the wheel over it) or as the
// outline needs, and a click or a drag lands on a hundredth of the sheet (1 mm on the smallest).
// The outline is always drawn closed, from its last corner back to its first. While a corner is
// dragged only the sheet and that corner's fields are drawn again, not the dialog.
//
// What is drawn is a draft: with the new profile's other fields it is sent by Make profile
// (`profile.create`), with a listed profile changed to this kind by its Change button, and for a
// listed profile of this kind by Set outline (`profile.change`, the profile's shape as the server
// listed it with these corners), offered only while the draft differs from what is listed. Each
// change to a draft is undone and redone on the sheet by its own Undo and Redo (not the model's),
// and Clear takes every corner out. A draft is not lost unasked: it stays when the dialog is
// closed and is there when it opens again, saying it is not sent; As it is listed asks first; and
// a page left with one not sent is asked about by the browser. A listed profile's draft is drawn
// again from the listing whenever that changes while the draft holds nothing of the person's own;
// one that does stays theirs until they send it or let it go. A draft can start from another
// profile's outline (its outer ring, as the server listed it): a new profile's, from any listed
// profile; a listed profile changed to this kind starts from its own.
//
// The page checks nothing of an outline: too few corners, edges that cross, a corner off the grid
// or too far out are the server's refusals, in its words in the profile's own part (under the
// form, for a new one). A corner's place is typed as any length is, and the server reads it as the
// profile commands read a size (`/profiles/length`): the draft takes the server's spelling of it
// (`0.1 m` is `100 mm`), or shows the server's words and keeps the corner where it was. So every
// corner of a draft is spelled as the server spells a length, millimetres exactly, whether the
// listing's, a typed one read, or written here from whole grid steps (a click, the middle of an
// edge): nothing is worked out in a float and sent. The server keeps an outline about the middle
// of its box and turning anticlockwise (construct-profiles' `own` kind), so a profile is listed,
// and drawn here again, moved so its box's middle is the sheet's and, if it was drawn clockwise,
// with its corners in the other order. An outline is one ring, with no hole, as construct-profiles
// keeps a person's own.

const SHEETS = [100, 200, 500, 1000, 2000, 4000]; // how far across a sheet may be, in millimetres
const NEW = ''; // the key of the new profile form's draft; a listed profile's is its ID, one changed to this kind `kind:<ID>`
const STEPS_PER_MM = 6400; // construct-params' grid
const UNDO_DEPTH = 100; // the most changes of a draft its Undo keeps

/**
 * A length as the server spells it (`12.7 mm`), in whole grid steps. The server's spelling is
 * exact, at most eight places of a millimetre (a step is 0.00015625 mm), so the nearest step to it
 * is it: rounding here only undoes the float's last place, it never moves a corner.
 */
const stepsOf = (text) => Math.round(Number.parseFloat(text) * STEPS_PER_MM) || 0;
/** A whole number of steps as the server spells it, exactly: 6400 is `1 mm`, 3200 is `0.5 mm` (as dimension.js writes one). */
function stepsText(n) {
  const sign = n < 0 ? '-' : '';
  const whole = Math.trunc(Math.abs(n) / STEPS_PER_MM);
  const rest = Math.abs(n) % STEPS_PER_MM;
  const places = rest ? `.${String(rest * 15625).padStart(8, '0').replace(/0+$/, '')}` : '';
  return `${sign}${whole}${places} mm`;
}
/** Where a corner is drawn on the sheet, in millimetres. */
const mmOf = (text) => stepsOf(text) / STEPS_PER_MM;
const sheetWords = (sheet) => (sheet < 1000 ? `${sheet} mm` : `${sheet / 1000} m`);
const copy = (corners) => corners.map(([u, v]) => [u, v]);
const spelled = (corners) => JSON.stringify(corners);

// The drafts, kept by model and key outside the dialog, so closing it loses none.
const DRAFTS = new Map();
const keyOf = (key) => `${C.model?.id ?? ''}\n${key}`;
const draftAt = (key) => DRAFTS.get(keyOf(key)) ?? null;
/** Whether a draft holds changes not sent: it differs from what it started from. */
const unsent = (draft) => spelled(draft.corners) !== draft.from;

/**
 * The draft under `key`, started from `corners` (as the server listed them, or none): drawn again
 * from them when they change while the draft holds nothing of the person's own.
 */
function draftOf(key, corners) {
  const from = spelled(corners);
  const draft = draftAt(key);
  if (draft && (draft.from === from || unsent(draft))) return draft;
  const fresh = { from, corners: copy(corners), picked: null, sheet: null, past: [], future: [], asking: false };
  DRAFTS.set(keyOf(key), fresh);
  return fresh;
}
const forget = (key) => DRAFTS.delete(keyOf(key));

/** The outer ring of an outline the server listed, in grid steps, as corners spelled as the server does. */
const ringCorners = (outline) => (outline?.[0] ?? []).map(([u, v]) => [stepsText(u), stepsText(v)]);

/** How far across the sheet is: as chosen, else the smallest that holds every corner with room. */
function sheetOf(draft) {
  if (draft.sheet) return draft.sheet;
  const reach = Math.max(0, ...draft.corners.flat().map((text) => Math.abs(mmOf(text))));
  return SHEETS.find((sheet) => sheet >= reach * 2.5) ?? SHEETS.at(-1);
}

/** The sheet: its grid, the outline closed, and a handle on each corner with its number. */
function sheetHtml(key, draft, off) {
  const sheet = sheetOf(draft);
  const half = sheet / 2;
  const tenth = sheet / 10;
  let grid = '';
  for (let at = -half + tenth; at < half; at += tenth) grid += `M${at} ${-half}V${half}M${-half} ${at}H${half}`;
  const at = draft.corners.map(([u, v]) => [mmOf(u), -mmOf(v)]);
  let html = `<svg class="profile-sheet${off ? ' off' : ''}" data-outline-sheet="${esc(key)}" data-sheet="${sheet}" viewBox="${-half} ${-half} ${sheet} ${sheet}" role="img" aria-label="The outline, drawn on a sheet ${sheetWords(sheet)} across">`;
  html += `<path class="sheet-grid" d="${grid}"/><path class="sheet-axes" d="M0 ${-half}V${half}M${-half} 0H${half}"/>`;
  if (at.length > 1) html += `<path class="sheet-outline" data-outline-path d="M${at.map(([x, y]) => `${x} ${y}`).join('L')}Z"/>`;
  at.forEach(([x, y], i) => {
    html += `<circle class="sheet-corner${draft.picked === i ? ' sel' : ''}" data-outline-corner="${i}" cx="${x}" cy="${y}" r="${sheet / 50}"/>`;
    html += `<text class="sheet-number" x="${x + sheet / 40}" y="${y - sheet / 40}" font-size="${sheet / 22}">${i + 1}</text>`;
  });
  return `${html}</svg>`;
}

/** Another listed profile's outline to start from, for a draft not yet made. */
function startFromHtml(key, off) {
  const k = esc(key);
  const others = (C.manage?.data?.profiles ?? []).filter((profile) => profile.outline?.[0]?.length && `kind:${profile.id}` !== key);
  if (!others.length) return '';
  const options = others.map((profile) => `<option value="${esc(profile.id)}">${esc(profile.name)}</option>`);
  return `<label class="fld"><span>Start from</span><select class="inp" data-chg="stackoutlinefrom" data-a="${k}" data-key="outline-from:${k}" aria-label="Start the outline from another profile's"${off}><option value="">Another profile's outline</option>${options.join('')}</select></label>`;
}

/** The draft's own part of the dialog: its sheet, how far across that is, and a row for each corner. */
function editor(key, draft, off, buttons, start) {
  const k = esc(key);
  const sheet = sheetOf(draft);
  const sheets = SHEETS.map((s) => `<option value="${s}"${s === sheet ? ' selected' : ''}>${sheetWords(s)} across</option>`);
  const zoom = (act, words, to) => `<button class="btn sm" data-act="${act}" data-a="${k}" data-key="${act === 'stackoutlinezoomin' ? 'outline-zoom-in' : 'outline-zoom-out'}:${k}" aria-label="${words}"${to ? '' : ' disabled'}>${words}</button>`;
  const at = SHEETS.indexOf(sheet);
  let html = `<div class="profile-outline" data-outline="${k}"><div class="profile-sheet-box">${sheetHtml(key, draft, off)}`;
  html += `<div class="stack-line">${zoom('stackoutlinezoomin', 'Zoom in', at > 0)}${zoom('stackoutlinezoomout', 'Zoom out', at < SHEETS.length - 1)}</div>`;
  html += `<label class="fld"><span>The sheet</span><select class="inp" data-chg="stackoutlinesheet" data-a="${k}" data-key="outline-sheet:${k}" aria-label="How far across the sheet is">${sheets.join('')}</select></label>${start}</div>`;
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
  const step = (act, words, can) => `<button class="btn sm" data-act="${act}" data-a="${k}" data-key="${act.replace('stackoutline', 'outline-')}:${k}"${can ? off : ' disabled'}>${words}</button>`;
  html += `<div class="stack-line mt"><button class="btn sm" data-act="stackoutlineadd" data-a="${k}" data-key="outline-add:${k}"${off}>Add a corner</button>`;
  html += `${step('stackoutlineundo', 'Undo', draft.past.length)}${step('stackoutlineredo', 'Redo', draft.future.length)}${step('stackoutlineclear', 'Clear', draft.corners.length)}${buttons}</div>`;
  return `${html}</div></div>`;
}

/** A listed profile's corners: the editor on its draft, with Set outline once it differs from what is listed. */
function shown(m, profile, size, off) {
  const listedNow = profile.shape[size.name];
  const draft = draftOf(profile.id, listedNow);
  const id = esc(profile.id);
  const differs = spelled(draft.corners) !== spelled(listedNow);
  const idle = differs ? off : ' disabled';
  let buttons =
    `<button class="btn pri sm" data-act="stackoutlineset" data-a="${id}" data-size="${esc(size.name)}" data-key="outline-set:${id}"${idle}>Set outline</button>` +
    `<button class="btn sm" data-act="stackoutlineagain" data-a="${id}" data-key="outline-again:${id}"${idle}>As it is listed</button>`;
  if (draft.asking) {
    buttons += `<span class="small" data-outline-asking>Lose the outline you drew?</span><button class="btn sm" data-act="stackoutlinelose" data-a="${id}" data-key="outline-lose:${id}">Lose it</button><button class="btn sm" data-act="stackoutlinekeep" data-a="${id}" data-key="outline-keep:${id}">Keep it</button>`;
  }
  const note = unsent(draft) ? '<p class="small faint" data-outline-unsent>The outline drawn here is not set yet.</p>' : '';
  // Said under the editor, so the sheet stays where it is under the pointer when the note comes.
  return editor(profile.id, draft, off, buttons, '') + note;
}

/** A profile to be made, or a listed one changed to this kind: the editor on a draft that starts from its own outline, or none. */
function drafted(m, key, size, off, start = []) {
  const draft = draftOf(key, start);
  const note = key === NEW || !unsent(draft) ? '' : '<p class="small faint" data-outline-unsent>The outline drawn here is not sent yet.</p>';
  return editor(key, draft, off, '', startFromHtml(key, off)) + note;
}

sizeEditors.set('corners', {
  shown,
  drafted,
  start: (profile) => ringCorners(profile.outline),
  typed: (m, key) => copy(draftAt(key)?.corners ?? []),
  made: (m, key) => forget(key),
});

/** Changes the draft under `key` by `change(draft)`, a step its Undo takes back, and draws the dialog again. */
function edit(draft, change) {
  draft.past.push(copy(draft.corners));
  if (draft.past.length > UNDO_DEPTH) draft.past.shift();
  draft.future = [];
  draft.asking = false;
  change(draft);
  renderManage();
}

CHG.stackoutlinesheet = (select) => {
  const draft = draftAt(select.dataset.a);
  if (!draft) return;
  draft.sheet = Number(select.value);
  renderManage();
};
/** The sheet one size nearer (`by` -1) or further (+1). */
function zoom(key, by) {
  const draft = draftAt(key);
  if (!draft) return;
  const at = SHEETS.indexOf(sheetOf(draft)) + by;
  if (at < 0 || at >= SHEETS.length) return;
  draft.sheet = SHEETS[at];
  renderManage();
}
ACT.stackoutlinezoomin = (button) => zoom(button.dataset.a, -1);
ACT.stackoutlinezoomout = (button) => zoom(button.dataset.a, 1);

// A corner's place typed: read by the server as a size is, and kept in its spelling.
CHG.stackoutlinecorner = async (input) => {
  const key = input.dataset.a;
  const i = Number(input.dataset.i);
  const axis = input.dataset.axis === 'u' ? 0 : 1;
  const draft = draftAt(key);
  if (!draft?.corners[i] || !C.model) return;
  const where = key === NEW ? 'new-profile' : 'profile-edit';
  let read;
  try {
    read = await api(`${modelUrl(C.model.id)}/profiles/length?typed=${encodeURIComponent(input.value)}`);
  } catch (error) {
    // The server's words, where the profile's refusals show; the corner stays where it was.
    if (C.manage?.form && key !== NEW) C.manage.form.at = key.replace(/^kind:/, '');
    C.problems.set(where, error.message);
    renderManage();
    return;
  }
  if (draftAt(key) !== draft || !draft.corners[i]) return; // the draft was let go of while the server read it
  C.problems.delete(where);
  if (draft.corners[i][axis] === read.length) {
    renderManage(); // the same place, in other words: no change
    return;
  }
  edit(draft, (d) => {
    d.corners[i][axis] = read.length;
  });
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
  edit(draft, (d) => {
    d.corners.splice(Number(button.dataset.i), 1);
    d.picked = null;
  });
};
/** Where a corner goes: after the one picked, else after the last. */
const placeAfter = (draft) => (draft.picked ?? draft.corners.length - 1) + 1;
ACT.stackoutlineadd = (button) => {
  const draft = draftAt(button.dataset.a);
  if (!draft) return;
  // Halfway along the edge that leaves the corner it follows, in whole grid steps (the step below
  // where the middle falls between two); the origin while there is no edge.
  const at = placeAfter(draft);
  const [a, b] = [draft.corners[at - 1], draft.corners[at % Math.max(draft.corners.length, 1)]];
  const middle = (i) => (a && b ? stepsText(Math.floor((stepsOf(a[i]) + stepsOf(b[i])) / 2)) : '0 mm');
  edit(draft, (d) => {
    d.corners.splice(at, 0, [middle(0), middle(1)]);
    d.picked = at;
  });
};
ACT.stackoutlineundo = (button) => {
  const draft = draftAt(button.dataset.a);
  const back = draft?.past.pop();
  if (!back) return;
  draft.future.push(draft.corners);
  draft.corners = back;
  draft.picked = null;
  renderManage();
};
ACT.stackoutlineredo = (button) => {
  const draft = draftAt(button.dataset.a);
  const again = draft?.future.pop();
  if (!again) return;
  draft.past.push(draft.corners);
  draft.corners = again;
  draft.picked = null;
  renderManage();
};
ACT.stackoutlineclear = (button) => {
  const draft = draftAt(button.dataset.a);
  if (!draft?.corners.length) return;
  edit(draft, (d) => {
    d.corners = [];
    d.picked = null;
  });
};
// Another profile's outline to start from: its outer ring, a step Undo takes back.
CHG.stackoutlinefrom = (select) => {
  const draft = draftAt(select.dataset.a);
  const from = C.manage?.data?.profiles.find((profile) => profile.id === select.value);
  if (!draft || !from?.outline) return;
  edit(draft, (d) => {
    d.corners = ringCorners(from.outline);
    d.picked = null;
    d.sheet = null;
  });
};
// As it is listed: asks first when the draft holds changes not sent.
ACT.stackoutlineagain = (button) => {
  const draft = draftAt(button.dataset.a);
  if (!draft) return;
  if (unsent(draft)) {
    draft.asking = true;
    renderManage();
    return;
  }
  forget(button.dataset.a);
  renderManage();
};
ACT.stackoutlinelose = (button) => {
  forget(button.dataset.a);
  renderManage();
};
ACT.stackoutlinekeep = (button) => {
  const draft = draftAt(button.dataset.a);
  if (draft) draft.asking = false;
  renderManage();
};
ACT.stackoutlineset = (button) => {
  const draft = draftAt(button.dataset.a);
  const profile = draft && listed(button.dataset.a);
  if (!profile?.shape) return;
  const shape = { ...profile.shape, [button.dataset.size]: copy(draft.corners) };
  manage('profile.change', { profile: profile.id, shape }, 'profile-edit', () => {
    forget(profile.id); // drawn again as the server now lists it: moved to its middle, turning anticlockwise
  });
};

// A page left with a draft not sent: the browser asks first.
window.addEventListener('beforeunload', (event) => {
  if (![...DRAFTS.values()].some(unsent)) return;
  event.preventDefault();
  event.returnValue = '';
});

// A click on the sheet puts a corner; a press on a corner picks it, and moving while pressed moves
// it. One drag is one step for Undo, and while it lasts only the sheet and the corner's two fields
// are drawn again; the dialog is drawn once, as it ends.
let moving = null; // { key, i, moved } of the corner under the pointer while it is pressed
const sheetAt = (key) => document.querySelector(`#stack-manage svg[data-outline-sheet="${CSS.escape(key)}"]`);

/** Where on the sheet a pointer is, as a corner is spelled: on a hundredth of the sheet, a whole millimetre or more. */
function pointOn(svg, event) {
  const box = svg.getBoundingClientRect();
  const sheet = Number(svg.dataset.sheet);
  const step = sheet / 100;
  const snap = (x) => stepsText(Math.round(x / step) * step * STEPS_PER_MM);
  return [snap(((event.clientX - box.left) / box.width - 0.5) * sheet), snap((0.5 - (event.clientY - box.top) / box.height) * sheet)];
}

/** The sheet and the moved corner's fields drawn again, the rest of the dialog as it is. */
function redrawSheet(key, draft, i) {
  const svg = sheetAt(key);
  if (!svg) return;
  svg.outerHTML = sheetHtml(key, draft, '');
  const [u, v] = draft.corners[i];
  const field = (axis) => document.querySelector(`#stack-manage [data-key="${CSS.escape(`outline-${axis}:${key}:${i}`)}"]`);
  if (field('u')) field('u').value = u;
  if (field('v')) field('v').value = v;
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
    moving = { key, i: Number(handle.dataset.outlineCorner), moved: false };
    draft.picked = moving.i;
    renderManage();
    return;
  }
  const at = placeAfter(draft);
  const point = pointOn(svg, event);
  moving = { key, i: at, moved: true }; // a corner put and then dragged is one step
  edit(draft, (d) => {
    d.corners.splice(at, 0, point);
    d.picked = at;
  });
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
  if (!moving.moved) {
    draft.past.push(copy(draft.corners));
    if (draft.past.length > UNDO_DEPTH) draft.past.shift();
    draft.future = [];
    draft.asking = false;
    moving.moved = true;
  }
  corner[0] = u;
  corner[1] = v;
  redrawSheet(moving.key, draft, moving.i);
});
const letGo = () => {
  const ended = moving;
  moving = null;
  if (ended?.moved) renderManage(); // its buttons: Set outline, Undo
};
window.addEventListener('pointerup', letGo);
window.addEventListener('pointercancel', letGo);
// The wheel over a sheet zooms it.
window.addEventListener(
  'wheel',
  (event) => {
    const over = event.target.closest?.('#stack-manage svg[data-outline-sheet]');
    if (!over || !event.deltaY) return;
    event.preventDefault();
    zoom(over.dataset.outlineSheet, event.deltaY < 0 ? -1 : 1);
  },
  { passive: false },
);
