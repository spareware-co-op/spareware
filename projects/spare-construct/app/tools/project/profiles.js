// Tool: the model's profiles, in a dialog (Manage, Profiles).

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { WORDS } from '../../core/channel.js';
import { STEP_WORDS } from '../../core/undo.js';
import { loadManage, manageField, openManage, renderManage } from '../../core/dialogs.js';
import { canEdit, capital, manage, newId, problem } from '../../core/problems.js';

// --- The model's profiles (Manage, Profiles) ---
// A profile is the cross-section a swept member is made from: a curtain wall's mullions today
// (construct-profiles' FORMAT.md; note CON-A4-F6-P1-member-profiles). The server lists the kinds
// of profile there are, each with its sizes, and the model's profiles, each with its shape as the
// profile commands take it, its box and its outline in grid steps (`/profiles`). The dialog shows
// each profile with a drawing of that outline, its name and one field for each size of its kind,
// and makes a new one of a chosen kind. Everything is one of four commands through the log:
// `profile.create`, `profile.change` (the profile's whole shape as the server listed it, with the
// one size changed), `profile.rename` and `profile.delete`. The page names no kind and no size: a
// kind's word and its sizes are read from the server's list, so a kind added there is listed, made
// and changed here with nothing written here. It checks nothing either: a refusal is the server's
// words in the profile's own section. A size that is not a length (the corners of a person's own
// outline) is shown, drafted and sent by the tool that draws it, which adds itself to
// `sizeEditors` (profile-outline.js); a kind with a size no tool draws is listed, renamed and
// deleted here, and not made.

Object.assign(WORDS, {
  'profile.create': 'made a profile',
  'profile.change': 'changed a profile',
  'profile.rename': 'renamed a profile',
  'profile.delete': 'deleted a profile',
});
Object.assign(STEP_WORDS, {
  'profile.create': 'making a profile',
  'profile.change': 'a change of a profile',
  'profile.rename': 'renaming a profile',
  'profile.delete': 'deleting a profile',
});

ACT.stackprofiles = () => openManage('profiles');

/** A kind's word or a size's name as a person reads it: `corner-angle` is "Corner angle". */
const words = (name) => capital(name.replaceAll('-', ' '));

/**
 * A drawing of an outline the server listed: its rings in grid steps, the outer one first and then
 * its holes, filled by the even-odd rule so a hollow shows clear. `v` is drawn up the page, as a
 * section is read, and the box round the outline is fitted in a square with a margin.
 */
function drawing(rings) {
  const corners = rings.flat();
  const us = corners.map(([u]) => u);
  const vs = corners.map(([, v]) => v);
  const [u0, u1, v0, v1] = [Math.min(...us), Math.max(...us), Math.min(...vs), Math.max(...vs)];
  const half = (Math.max(u1 - u0, v1 - v0) / 2) * 1.16;
  const [cu, cv] = [(u0 + u1) / 2, (v0 + v1) / 2];
  const path = rings.map((ring) => `M${ring.map(([u, v]) => `${u} ${-v}`).join('L')}Z`).join('');
  return `<svg viewBox="${cu - half} ${-cv - half} ${2 * half} ${2 * half}" role="img" aria-label="Its outline"><path d="${path}"/></svg>`;
}

/** What a profile is, in a line: its kind, whether it is for a corner, and its box. */
function summary(profile) {
  const corner = profile.corner ? ', for a corner' : '';
  return `${words(profile.shape.shape)}${corner}, ${profile.width} by ${profile.depth}`;
}

/**
 * How a size that is not a length is shown and typed, by what it holds (`corners`): each added by
 * the tool that draws it. `shown(m, profile, size, off)` is its part of a listed profile, under the
 * profile's fields; `drafted(m, size, off)` its part of the new profile form; `typed(m, size)` what
 * the form sends for it; and `made(m)` is told once the form's profile is made, to start afresh.
 */
const sizeEditors = new Map();

/** One profile: its drawing, its name, what it is, and a field for each size of its kind. */
function section(m, profile, off) {
  const id = esc(profile.id);
  const label = esc(profile.name);
  let html = `<section data-profile="${id}"><div class="stack-line">`;
  html += `<span class="profile-drawing" data-profile-drawing>${profile.outline ? drawing(profile.outline) : ''}</span>`;
  html += `<input class="inp" data-chg="stackprofilerename" data-profile="${id}" data-key="profile-name:${id}" value="${label}" aria-label="Name of the profile ${label}"${off}>`;
  if (profile.shape) html += `<span class="small faint" data-profile-summary>${esc(summary(profile))}</span>`;
  html += `<button class="btn sm" data-act="stackprofiledelete" data-a="${id}" data-key="profile-delete:${id}" aria-label="Delete the profile ${label}"${off}>Delete</button></div>`;
  if (profile.shape) {
    const kind = m.data.kinds.find((k) => k.shape === profile.shape.shape);
    let drawn = '';
    html += '<table class="props">';
    for (const size of kind?.sizes ?? []) {
      const held = profile.shape[size.name];
      if (size.holds === 'length') {
        html += prow(esc(words(size.name)), `<input class="inp" data-chg="stackprofilesize" data-profile="${id}" data-a="${esc(size.name)}" data-key="profile-size:${id}:${esc(size.name)}" value="${esc(held)}" aria-label="${label}: ${esc(size.name)}"${off}>`);
      } else if (sizeEditors.has(size.holds)) {
        drawn += sizeEditors.get(size.holds).shown(m, profile, size, off);
      } else {
        html += prow(esc(words(size.name)), `<span class="faint" data-profile-undrawn>Not changed here</span>`);
      }
    }
    html += `</table>${drawn}`;
  } else {
    html += `<div class="note bad small" data-profile-unread>${esc(profile.refusal)}</div>`;
  }
  if (m.form.at === profile.id) html += problem('profile-edit');
  return `${html}</section>`;
}

/** The kinds a new profile can be made of here: those whose every size is a length or is drawn by a tool. */
const typedKinds = (kinds) => kinds.filter((kind) => kind.sizes.every((size) => size.holds === 'length' || sizeEditors.has(size.holds)));

/** The form that makes a new profile: its name, its kind, and a field for each size of that kind. */
function newProfile(m, off) {
  const kinds = typedKinds(m.data.kinds);
  const chosen = kinds.find((kind) => kind.shape === m.form.kind) ?? kinds[0];
  if (!chosen) return '';
  const options = kinds.map((kind) => `<option value="${esc(kind.shape)}"${kind === chosen ? ' selected' : ''}>${esc(words(kind.shape))}</option>`);
  let html = '<h3 class="mt2">New profile</h3><div class="grid2">';
  html += `<label class="fld"><span>Name</span><input class="inp" data-draft data-enter="stacknewprofile" data-key="new-profile-name"${off}></label>`;
  html += `<label class="fld"><span>Kind</span><select class="inp" data-chg="stackprofilekind" data-key="new-profile-kind"${off}>${options.join('')}</select></label>`;
  let drawn = '';
  for (const size of chosen.sizes) {
    if (size.holds === 'length') {
      html += `<label class="fld"><span>${esc(words(size.name))}</span><input class="inp" data-draft data-enter="stacknewprofile" data-new-profile-size="${esc(size.name)}" data-key="new-profile-size:${esc(size.name)}" placeholder="50 mm"${off}></label>`;
    } else {
      drawn += sizeEditors.get(size.holds).drafted(m, size, off);
    }
  }
  html += `</div>${drawn}`;
  html += `<div class="stack-line mt"><button class="btn pri sm" data-act="stacknewprofile" data-key="new-profile-make"${off}>Make profile</button></div>`;
  return html + problem('new-profile');
}

function profilesHtml(m) {
  const off = canEdit() ? '' : ' disabled';
  const { profiles, least, most } = m.data;
  let html = `<p class="small muted">The profiles of this model: the cross-sections its mullions and other swept members are made from. Change a profile and every member made from it changes. Every size is from ${esc(least)} to ${esc(most)}.</p>`;
  if (!profiles.length) html += '<p class="small faint" data-profiles="none">This model has no profiles yet.</p>';
  for (const profile of profiles) html += section(m, profile, off);
  return html + newProfile(m, off);
}

/**
 * The profile `id` as the server listed it since the last change to any profile or type, never an
 * older listing (which would send back sizes another person has changed since); until it has
 * come again, nothing is sent and the person is told. Its section is where a refusal shows.
 */
function listed(id) {
  const m = C.manage;
  if (m?.which !== 'profiles' || !m.data) return null;
  if (m.data.epoch !== C.paramsEpoch) {
    say('The profiles are being read again: change it once they show.');
    loadManage();
    return null;
  }
  m.form.at = id;
  return m.data.profiles.find((profile) => profile.id === id) ?? null;
}

CHG.stackprofilerename = (input) => {
  const profile = listed(input.dataset.profile);
  if (profile) manage('profile.rename', { profile: profile.id, name: input.value }, 'profile-edit');
};
CHG.stackprofilesize = (input) => {
  const profile = listed(input.dataset.profile);
  if (!profile?.shape) return;
  manage('profile.change', { profile: profile.id, shape: { ...profile.shape, [input.dataset.a]: input.value } }, 'profile-edit');
};
ACT.stackprofiledelete = (button) => {
  const profile = listed(button.dataset.a);
  if (profile) manage('profile.delete', { profile: profile.id }, 'profile-edit');
};
CHG.stackprofilekind = (select) => {
  C.manage.form.kind = select.value;
  renderManage();
};
ACT.stacknewprofile = () => {
  const m = C.manage;
  if (m?.which !== 'profiles' || !m.data) return;
  const kinds = typedKinds(m.data.kinds);
  const kind = kinds.find((k) => k.shape === manageField('new-profile-kind').value) ?? kinds[0];
  if (!kind) return;
  const shape = { shape: kind.shape };
  for (const size of kind.sizes) {
    shape[size.name] = size.holds === 'length' ? manageField(`new-profile-size:${size.name}`).value : sizeEditors.get(size.holds).typed(m, size);
  }
  manage('profile.create', { profile: newId('PF'), name: manageField('new-profile-name').value, shape }, 'new-profile', () => {
    for (const field of $$('#stack-manage [data-key="new-profile-name"], #stack-manage [data-new-profile-size]')) field.value = '';
    for (const size of kind.sizes) sizeEditors.get(size.holds)?.made?.(m);
    renderManage();
  });
};

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md). The
// listing is stamped with the count of changes to types and profiles it was read at (`epoch`), so
// a change is never made from an older one.
register.dialogs({
  id: 'profiles',
  order: 70,
  title: 'Profiles',
  load: async (base, get) => {
    const epoch = C.paramsEpoch;
    return { ...(await get(`${base}/profiles`)), epoch };
  },
  html: (m) => profilesHtml(m),
});
register.holds({ id: 'profiles', order: 20, where: ['profile-edit'], reread: () => loadManage() });
register.ribbons({
  id: 'profiles',
  order: 87,
  ribbon: (config) => {
    config.tabs.find((t) => t.id === 'man')?.panels.push({
      label: 'Profiles',
      items: [
        { label: 'Profiles', icon: 'props', act: 'stackprofiles', tip: 'The profiles of this model: the cross-sections its mullions and other swept members are made from, each a kind set by its sizes.', disabled: !C.model },
      ],
    });
  },
});

export { drawing, listed, sizeEditors };
