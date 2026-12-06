// Tool: the mullions of the model's curtain wall and sloped glazing types, in a dialog (Manage,
// Mullions).

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { loadManage, openManage, renderManage } from '../../core/dialogs.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { drawing, profilesPanel } from '../project/profiles.js';

// --- What a curtain wall or sloped glazing type's mullions are made of (Manage, Mullions) ---
// A curtain wall type has six places a mullion stands: on its vertical grid lines and on its
// horizontal ones, between panels, and on each of its four borders on its own: its start (the left
// end, seen from outside), its end, its foot and its head (construct-model's FORMAT.md, "Curtain
// walls"). A sloped glazing type has the same six, its borders on each face's edges: a verge at
// the eaves' start or end, the eaves, and the ridge and hips. Each has none, a rectangle of a width
// and a depth, or is made from one of the model's profiles (note CON-A4-F6-P1-member-profiles).
// The dialog lists the model's curtain wall types (`/curtain-types`) and sloped glazing types (the
// roof types listed with `glazing`, `/roof-types`) as the server lists them, and for each place a
// picker of what stands there: none, a rectangle, or any of the model's profiles (`/profiles`),
// with its offset across and its material. The server lists a pair of borders that are alike once
// (`border-vertical`, `border-horizontal`); the page reads that pair at each of its two places, and
// a change sends every border on its own. A change is one `curtain.type.spec`: the type's whole
// grid and parts as the server listed them, with the one place changed, so every curtain wall or
// sloped glazing of the type is built again. The page checks nothing: a profile that does not fit
// a place (a corner profile anywhere but a curtain wall's two ends, any profile on sloped glazing)
// is refused in the server's words, in the type's own part.
//
// Choosing a rectangle where a profile stood keeps the profile's box as the rectangle's width and
// depth; where nothing stood, it takes that place's mullion from the server's default curtain wall
// types (the list's `defaults`), as it takes the material for a profile chosen there. The page
// holds no size and no material of its own.

ACT.stackmullions = () => openManage('mullions');

/** The six places, by the words the commands name them with, and what a person reads, each kind. */
const PLACES = {
  curtain: [
    ['interior-vertical', 'On the vertical lines'],
    ['interior-horizontal', 'On the horizontal lines'],
    ['border-start', 'At the start, the left end seen from outside'],
    ['border-end', 'At the end, the right end seen from outside'],
    ['border-foot', 'At the foot'],
    ['border-head', 'At the head'],
  ],
  glazing: [
    ['interior-vertical', 'On the bars up the slope'],
    ['interior-horizontal', 'On the transoms along the slope'],
    ['border-start', "On a verge at the eaves' start"],
    ['border-end', "On a verge at the eaves' end"],
    ['border-foot', 'On the eaves'],
    ['border-head', 'On the ridge, the hips and any other edge'],
  ],
};

/** Each border's pair, as the server names the two once where they are alike. */
const PAIR = { 'border-start': 'border-vertical', 'border-end': 'border-vertical', 'border-foot': 'border-horizontal', 'border-head': 'border-horizontal' };

/** A type's mullions with every place on its own: a pair the server named once, at both its places. */
function own(mullions = {}) {
  const out = {};
  for (const [word] of PLACES.curtain) {
    const held = mullions[word] ?? mullions[PAIR[word]];
    if (held) out[word] = held;
  }
  return out;
}

/** The mullion the server's default types have at `place`, or at any place where none has one there. */
function defaultMullion(view, place) {
  const slots = view.defaults.map((d) => own(d.spec?.mullions));
  return slots.map((s) => s[place]).find((s) => s?.width) ?? slots.flatMap((s) => Object.values(s)).find((s) => s?.width) ?? null;
}

/** The model's types the dialog lists: its curtain wall types, then its sloped glazing types. */
function typesOf(m) {
  const curtains = m.data.types.types.map((t) => ({ id: t.id, name: t.name, spec: t.spec, kind: 'curtain' }));
  const glazing = m.data.roofs.types.filter((t) => t.glazing).map((t) => ({ id: t.id, name: t.name, spec: t.glazing, kind: 'glazing' }));
  return [...curtains, ...glazing];
}

/** One place of one type: what stands there, and its sizes, offset and material. */
function place(m, type, [word, label], off) {
  const { types: view, profiles } = m.data;
  const held = own(type.spec.mullions)[word] ?? null;
  const key = `${esc(type.id)}:${word}`;
  const at = `data-mullion-type="${esc(type.id)}" data-mullion-place="${word}"`;
  const named = `${esc(type.name)}, ${label.toLowerCase()}`;
  const profile = held?.profile ? profiles.profiles.find((p) => p.id === held.profile) : null;
  const made = !held ? 'none' : held.profile ? `profile:${held.profile}` : 'rectangle';
  const option = (value, words) => `<option value="${esc(value)}"${value === made ? ' selected' : ''}>${esc(words)}</option>`;
  let options = option('none', 'None') + option('rectangle', 'A rectangle');
  for (const p of profiles.profiles) options += option(`profile:${p.id}`, `${p.name}${p.corner ? ', for a corner' : ''}`);
  if (held?.profile && !profile) options += option(made, `${held.profile}, which this model lacks`);
  let html = `<span class="lbl">${esc(label)}</span><table class="props" data-mullion-place="${word}" data-mullion-made="${esc(made)}">`;
  html += prow('Made of', `<select class="inp" data-chg="stackmullionmade" ${at} data-key="mullion-made:${key}" aria-label="${named}: made of"${off}>${options}</select>`);
  const field = (name, words) =>
    prow(words, `<input class="inp" data-chg="stackmullionfield" ${at} data-a="${name}" data-key="mullion-${name}:${key}" value="${esc(held[name] ?? '')}" aria-label="${named}: ${words.toLowerCase()}"${off}>`);
  if (held && !held.profile) html += field('width', 'Width') + field('depth', 'Depth');
  if (profile?.outline) {
    html += prow('Its box', `<span class="profile-drawing" data-mullion-drawing>${drawing(profile.outline)}</span> <span data-mullion-box>${esc(profile.width)} by ${esc(profile.depth)}</span>`);
  }
  if (held) {
    html += field('offset', type.kind === 'glazing' ? 'Offset across the glass' : 'Offset across the wall');
    const materials = view.materials.map((mat) => `<option value="${esc(mat.id)}"${mat.id === held.material ? ' selected' : ''}>${esc(mat.name)}</option>`);
    html += prow('Material', `<select class="inp" data-chg="stackmullionfield" ${at} data-a="material" data-key="mullion-material:${key}" aria-label="${named}: material"${off}>${materials.join('')}</select>`);
  }
  return `${html}</table>`;
}

function mullionsHtml(m) {
  const off = canEdit() ? '' : ' disabled';
  const types = typesOf(m);
  let html = '<p class="small muted">What the mullions of each curtain wall and sloped glazing type are made of, at each place: none, a rectangle, or one of this model\'s profiles. Change one and every curtain wall or sloped glazing of the type is built again.</p>';
  if (!types.length) html += '<p class="small faint" data-mullion-types="none">This model has no curtain wall or sloped glazing types yet: the Curtain Wall tool makes the first.</p>';
  for (const type of types) {
    const what = type.kind === 'glazing' ? 'Sloped glazing type' : 'Curtain wall type';
    html += `<section data-mullion-type="${esc(type.id)}" data-mullion-kind="${type.kind}"><h3 class="mt2">${esc(type.name)} <span class="small faint">${what}</span></h3>`;
    for (const each of PLACES[type.kind]) html += place(m, type, each, off);
    if (m.form.at === type.id) html += problem('mullion-edit');
    html += '</section>';
  }
  return html;
}

/**
 * Sends the type a control belongs to with its one place changed: the type as the server listed
 * it since the last change to any type or profile, never an older listing (which would send back
 * what another person has changed since); until it has come again, nothing is sent and the person
 * is told. `change` is given what stands at the place now (null for none) and answers with what
 * shall (null for none), or with undefined to send nothing (the dialog then shows the type as
 * listed again). Every border is sent on its own, so the one changed leaves its pair's other as it
 * was.
 */
function changePlace(control, change) {
  const m = C.manage;
  if (m?.which !== 'mullions' || !m.data) return;
  if (m.data.epoch !== C.paramsEpoch) {
    say('The curtain wall and sloped glazing types are being read again: change it once they show.');
    loadManage();
    return;
  }
  const { mullionType: id, mullionPlace: word } = control.dataset;
  const type = typesOf(m).find((t) => t.id === id);
  if (!type) return;
  m.form.at = id;
  const spec = JSON.parse(JSON.stringify(type.spec));
  spec.mullions = own(spec.mullions);
  const next = change(spec.mullions[word] ?? null, word);
  if (next === undefined) {
    renderManage();
    return;
  }
  if (next === null) delete spec.mullions[word];
  else spec.mullions[word] = next;
  manage('curtain.type.spec', { type: id, spec }, 'mullion-edit');
}

CHG.stackmullionmade = (select) => {
  const { types: view, profiles } = C.manage?.data ?? {};
  const chosen = select.value;
  changePlace(select, (held, word) => {
    if (chosen === 'none') return null;
    const like = held ?? defaultMullion(view, word);
    if (!like) {
      say('The server lists no mullion to start from.');
      return undefined;
    }
    const kept = { ...(held?.offset ? { offset: held.offset } : {}), material: like.material };
    if (chosen !== 'rectangle') return { profile: chosen.slice('profile:'.length), ...kept };
    // A rectangle: the box of the profile that stood there, else the default mullion's.
    const box = (held?.profile && profiles.profiles.find((p) => p.id === held.profile && p.width)) || defaultMullion(view, word);
    return box ? { width: box.width, depth: box.depth, ...kept } : undefined;
  });
};
CHG.stackmullionfield = (control) => {
  changePlace(control, (held) => (held ? { ...held, [control.dataset.a]: control.value } : undefined));
};

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md). The
// listing is stamped with the count of changes to types and profiles it was read at (`epoch`), so
// a change is never made from an older one.
register.dialogs({
  id: 'mullions',
  order: 71,
  title: 'Mullions',
  load: async (base, get) => {
    const epoch = C.paramsEpoch;
    const [types, roofs, profiles] = await Promise.all([get(`${base}/curtain-types`), get(`${base}/roof-types`), get(`${base}/profiles`)]);
    return { types, roofs, profiles, epoch };
  },
  html: (m) => mullionsHtml(m),
});
register.holds({ id: 'mullions', order: 21, where: ['mullion-edit'], reread: () => loadManage() });
// Its button stands in the Profiles panel, after the Profiles button, found by the panel's ID.
register.ribbons({
  id: 'mullions',
  order: 88,
  ribbon: (config) => {
    profilesPanel(config)?.items.push(
      { label: 'Mullions', icon: 'props', act: 'stackmullions', tip: 'What the mullions of each curtain wall and sloped glazing type are made of, at each place: none, a rectangle, or one of this model\'s profiles.', disabled: !C.model },
    );
  },
});
