// Tool: the mullions of the model's curtain wall types, in a dialog (Manage, Mullions).

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { loadManage, openManage, renderManage } from '../../core/dialogs.js';
import { canEdit, manage, problem } from '../../core/problems.js';
import { drawing } from '../project/profiles.js';

// --- What a curtain wall type's mullions are made of (Manage, Mullions) ---
// A curtain wall type has four places a mullion stands: on its vertical grid lines and on its
// horizontal ones, between panels, and at its two ends and at its foot and head (construct-model's
// FORMAT.md, "Curtain walls"). Each has none, a rectangle of a width and a depth, or is made from
// one of the model's profiles (note CON-A4-F6-P1-member-profiles). The dialog lists the model's
// curtain wall types as the server lists them (`/curtain-types`), and for each place a picker of
// what stands there: none, a rectangle, or any of the model's profiles (`/profiles`), with its
// offset across the wall and its material. A change is one `curtain.type.spec`: the type's whole
// grid and parts as the server listed them, with the one place changed, so every curtain wall of
// the type is built again. The page checks nothing: a profile that does not fit a place (a corner
// profile anywhere but the ends) is refused in the server's words, in the type's own part.
//
// Choosing a rectangle where a profile stood keeps the profile's box as the rectangle's width and
// depth; where nothing stood, it takes that place's mullion from the server's default types (the
// list's `defaults`), as it takes the material for a profile chosen there. The page holds no size
// and no material of its own.

ACT.stackmullions = () => openManage('mullions');

/** The four places, by the words the commands name them with, and what a person reads. */
const PLACES = [
  ['interior-vertical', 'On the vertical lines'],
  ['interior-horizontal', 'On the horizontal lines'],
  ['border-vertical', 'At the two ends'],
  ['border-horizontal', 'At the foot and the head'],
];

/** The mullion the server's default types have at `place`, or at any place where none has one there. */
function defaultMullion(view, place) {
  const slots = view.defaults.map((d) => d.spec?.mullions ?? {});
  return slots.map((s) => s[place]).find((s) => s?.width) ?? slots.flatMap((s) => Object.values(s)).find((s) => s?.width) ?? null;
}

/** One place of one type: what stands there, and its sizes, offset and material. */
function place(m, type, [word, label], off) {
  const { types: view, profiles } = m.data;
  const held = type.spec.mullions?.[word] ?? null;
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
    html += field('offset', 'Offset across the wall');
    const materials = view.materials.map((mat) => `<option value="${esc(mat.id)}"${mat.id === held.material ? ' selected' : ''}>${esc(mat.name)}</option>`);
    html += prow('Material', `<select class="inp" data-chg="stackmullionfield" ${at} data-a="material" data-key="mullion-material:${key}" aria-label="${named}: material"${off}>${materials.join('')}</select>`);
  }
  return `${html}</table>`;
}

function mullionsHtml(m) {
  const off = canEdit() ? '' : ' disabled';
  const { types } = m.data.types;
  let html = '<p class="small muted">What the mullions of each curtain wall type are made of: none, a rectangle, or one of this model\'s profiles. Change one and every curtain wall of the type is built again.</p>';
  if (!types.length) html += '<p class="small faint" data-mullion-types="none">This model has no curtain wall types yet: the Curtain Wall tool makes the first.</p>';
  for (const type of types) {
    html += `<section data-mullion-type="${esc(type.id)}"><h3 class="mt2">${esc(type.name)}</h3>`;
    for (const each of PLACES) html += place(m, type, each, off);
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
 * listed again).
 */
function changePlace(control, change) {
  const m = C.manage;
  if (m?.which !== 'mullions' || !m.data) return;
  if (m.data.epoch !== C.paramsEpoch) {
    say('The curtain wall types are being read again: change it once they show.');
    loadManage();
    return;
  }
  const { mullionType: id, mullionPlace: word } = control.dataset;
  const type = m.data.types.types.find((t) => t.id === id);
  if (!type) return;
  m.form.at = id;
  const spec = JSON.parse(JSON.stringify(type.spec));
  spec.mullions ??= {};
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
    const [types, profiles] = await Promise.all([get(`${base}/curtain-types`), get(`${base}/profiles`)]);
    return { types, profiles, epoch };
  },
  html: (m) => mullionsHtml(m),
});
register.holds({ id: 'mullions', order: 21, where: ['mullion-edit'], reread: () => loadManage() });
register.ribbons({
  id: 'mullions',
  order: 88,
  ribbon: (config) => {
    const manageTab = config.tabs.find((t) => t.id === 'man');
    const item = { label: 'Mullions', icon: 'props', act: 'stackmullions', tip: 'What the mullions of each curtain wall type are made of: none, a rectangle, or one of this model\'s profiles.', disabled: !C.model };
    const panel = manageTab?.panels.find((p) => p.label === 'Profiles');
    if (panel) panel.items.push(item);
    else manageTab?.panels.push({ label: 'Mullions', items: [item] });
  },
});
