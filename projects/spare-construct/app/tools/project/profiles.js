// Tool: the model's profiles, in a dialog (Manage, Profiles).

import { register } from '../../core/registry.js';
import { C, say } from '../../core/state.js';
import { WORDS, letGo } from '../../core/channel.js';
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
// kind's word, its name as a person reads it and its sizes are read from the server's list, so a
// kind added there is listed, made and changed here with nothing written here. It checks nothing
// either: a refusal is the server's words in the profile's own section. A size that is not a length
// (the corners of a person's own outline) is shown, drafted and sent by the tool that draws it,
// which adds itself to `sizeEditors` (profile-outline.js); a kind with a size no tool draws is
// listed, renamed, copied and deleted here, and not made, nor another profile changed to it.
//
// Each profile also shows what is made from it, as the server lists it, before it is changed or
// taken out; one in use is taken out only with another profile in its place, which every member
// made from it is then made from (`profile.delete` with `instead`, one entry). A profile is copied
// (`profile.create` with its shape, named as a type's copy is), and changed to another kind: the
// new kind's sizes are drafted, those of the same name carried over, and sent as its whole shape.
// A profile another person is working on (their claim, from a change of theirs in the last 30 s)
// says so and cannot be changed here until they let go; one this person holds offers to let go.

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

/** A size's name as a person reads it: `wall` is "Wall". */
const words = (name) => capital(name.replaceAll('-', ' '));

/** The kind whose word is `word`, as the server listed it, or undefined. */
const kindOf = (m, word) => m.data.kinds.find((kind) => kind.shape === word);

/** A kind as a person reads it: its own name, as the server listed it ("I section", "Own outline"). */
const kindName = (m, word) => kindOf(m, word)?.name ?? word;

/** One of a kind, as a person says it: "a Rectangle", "an I section". */
const oneOf = (name) => `${/^[aeiou]/i.test(name) ? 'an' : 'a'} ${name}`;

/** The claim another person holds on the profile `id` now, or null. */
function heldByOther(id) {
  const claim = C.claims.get(id);
  return claim && claim.until_ms > Date.now() && claim.person !== C.me.person.id ? claim : null;
}

/** Whether this person holds the profile `id` now. */
function heldByMe(id) {
  const claim = C.claims.get(id);
  return Boolean(claim && claim.until_ms > Date.now() && claim.person === C.me.person.id);
}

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

/**
 * How a size that is not a length is shown and drafted, by what it holds (`corners`): each added by
 * the tool that draws it. `shown(m, profile, size, off)` is its part of a listed profile of its
 * kind, under the profile's fields; `drafted(m, key, size, off, start)` its part of a profile to be
 * made, the new profile form's (`key` '') or a listed profile's changed to its kind (`kind:<ID>`,
 * started from `start(profile)`, what that profile is now); `typed(m, key)` what is sent for it; and
 * `made(m, key)` is told once that profile is made or changed, to start afresh.
 */
const sizeEditors = new Map();

/** What a profile is, in a line: its kind, whether it is for a corner, and its box. */
function summary(m, profile) {
  const corner = profile.corner ? ', for a corner' : '';
  return `${kindName(m, profile.shape.shape)}${corner}, ${profile.width} by ${profile.depth}`;
}

/** What is made from a profile, as the server listed it: each member, in words. */
function usedHtml(profile) {
  if (!profile.used?.length) return '<p class="small faint" data-profile-used="none">Nothing is made from it yet.</p>';
  return `<ul class="small" data-profile-used>${profile.used.map((use) => `<li>${esc(use)}</li>`).join('')}</ul>`;
}

/** Taking out a profile in use: which profile its members are made from instead. */
function insteadHtml(m, profile, off) {
  const id = esc(profile.id);
  const others = m.data.profiles.filter((other) => other.id !== profile.id && other.shape);
  const options = others.map((other) => `<option value="${esc(other.id)}">${esc(other.name)}</option>`);
  let html = `<div class="stack-line" data-profile-instead><span class="small">Every member made from it is made from another profile instead:</span>`;
  html += `<select class="inp" data-draft data-key="profile-instead:${id}" aria-label="The profile in its place"${off}>${options.join('')}</select>`;
  html += `<button class="btn sm" data-act="stackprofiledeleteinstead" data-a="${id}" data-key="profile-delete-instead:${id}"${others.length ? off : ' disabled'}>Delete, with that one in its place</button>`;
  html += `<button class="btn sm" data-act="stackprofilekeep" data-a="${id}" data-key="profile-keep:${id}">Keep it</button></div>`;
  return html;
}

/** A listed profile's kind, and its sizes: the kind it has, or the one picked for it, drafted. */
function sizesHtml(m, profile, off) {
  const id = esc(profile.id);
  const label = esc(profile.name);
  const kinds = typedKinds(m.data.kinds);
  const own = kindOf(m, profile.shape.shape);
  const offered = kinds.includes(own) ? kinds : [own, ...kinds].filter(Boolean);
  const picked = kindOf(m, m.form.kindOf?.[profile.id]) ?? own;
  const options = offered.map((kind) => `<option value="${esc(kind.shape)}"${kind === picked ? ' selected' : ''}>${esc(kind.name)}</option>`);
  let html = '<table class="props">';
  html += prow('Kind', `<select class="inp" data-chg="stackprofilekindof" data-profile="${id}" data-key="profile-kind:${id}" aria-label="${label}: its kind"${off}>${options.join('')}</select>`);
  if (picked !== own) {
    // Another kind, drafted: its sizes, each of a name the profile has carried over; a size a tool
    // draws starts from what the profile is now.
    let drawn = '';
    for (const size of picked.sizes) {
      if (size.holds !== 'length') {
        const editor = sizeEditors.get(size.holds);
        drawn += editor.drafted(m, `kind:${profile.id}`, size, off, editor.start(profile));
        continue;
      }
      const carried = typeof profile.shape[size.name] === 'string' ? profile.shape[size.name] : '';
      html += prow(esc(words(size.name)), `<input class="inp" data-draft data-enter="stackprofilerekind" data-profile="${id}" data-key="profile-rekind-size:${id}:${esc(size.name)}" value="${esc(carried)}" placeholder="50 mm" aria-label="${label}: ${esc(size.name)}, as ${esc(oneOf(picked.name))}"${off}>`);
    }
    html += `</table>${drawn}`;
    html += `<div class="stack-line" data-profile-rekind><button class="btn pri sm" data-act="stackprofilerekind" data-profile="${id}" data-key="profile-rekind:${id}"${off}>Change it to ${esc(oneOf(picked.name))}</button>`;
    html += `<button class="btn sm" data-act="stackprofilekeepkind" data-a="${id}" data-key="profile-keepkind:${id}">Keep it ${esc(oneOf(own?.name ?? profile.shape.shape))}</button></div>`;
    return html;
  }
  let drawn = '';
  for (const size of own?.sizes ?? []) {
    const held = profile.shape[size.name];
    if (size.holds === 'length') {
      html += prow(esc(words(size.name)), `<input class="inp" data-chg="stackprofilesize" data-profile="${id}" data-a="${esc(size.name)}" data-key="profile-size:${id}:${esc(size.name)}" value="${esc(held)}" aria-label="${label}: ${esc(size.name)}"${off}>`);
    } else if (sizeEditors.has(size.holds)) {
      drawn += sizeEditors.get(size.holds).shown(m, profile, size, off);
    } else {
      html += prow(esc(words(size.name)), '<span class="faint" data-profile-undrawn>Not changed here</span>');
    }
  }
  return `${html}</table>${drawn}`;
}

/**
 * One profile: its drawing, its name, what it is, what is made from it, its kind and a field for
 * each size of that kind; who else is working on it, or that this person is.
 */
function section(m, profile, everyone) {
  const id = esc(profile.id);
  const label = esc(profile.name);
  const other = heldByOther(profile.id);
  const off = other ? ' disabled' : everyone;
  let html = `<section data-profile="${id}"><div class="stack-line">`;
  html += `<span class="profile-drawing" data-profile-drawing>${profile.outline ? drawing(profile.outline) : ''}</span>`;
  html += `<input class="inp" data-chg="stackprofilerename" data-profile="${id}" data-key="profile-name:${id}" value="${label}" aria-label="Name of the profile ${label}"${off}>`;
  if (profile.shape) html += `<span class="small faint" data-profile-summary>${esc(summary(m, profile))}</span>`;
  if (profile.shape) html += `<button class="btn sm" data-act="stackprofilecopy" data-a="${id}" data-key="profile-copy:${id}" aria-label="Copy the profile ${label}"${everyone}>Copy</button>`;
  html += `<button class="btn sm" data-act="stackprofiledelete" data-a="${id}" data-key="profile-delete:${id}" aria-label="Delete the profile ${label}"${off}>Delete</button></div>`;
  if (other) html += `<div class="note small" data-profile-held>${esc(other.name)} is working on this.</div>`;
  else if (heldByMe(profile.id)) html += `<div class="stack-line small" data-profile-mine><span class="faint">You are working on this.</span><button class="btn sm" data-act="stackprofileletgo" data-a="${id}" data-key="profile-letgo:${id}">Let go</button></div>`;
  html += usedHtml(profile);
  if (m.form.deleting === profile.id) html += insteadHtml(m, profile, off);
  if (profile.shape) html += sizesHtml(m, profile, off);
  else html += `<div class="note bad small" data-profile-unread>${esc(profile.refusal)}</div>`;
  if (m.form.at === profile.id) html += problem('profile-edit');
  return `${html}</section>`;
}

/** The kinds a profile can be made of, or changed to, here: those whose every size is a length or is drawn by a tool. */
const typedKinds = (kinds) => kinds.filter((kind) => kind.sizes.every((size) => size.holds === 'length' || sizeEditors.has(size.holds)));

/** The form that makes a new profile: its name, its kind, and a field for each size of that kind. */
function newProfile(m, off) {
  const kinds = typedKinds(m.data.kinds);
  const chosen = kinds.find((kind) => kind.shape === m.form.kind) ?? kinds[0];
  if (!chosen) return '';
  const options = kinds.map((kind) => `<option value="${esc(kind.shape)}"${kind === chosen ? ' selected' : ''}>${esc(kind.name)}</option>`);
  let html = '<h3 class="mt2">New profile</h3><div class="grid2">';
  html += `<label class="fld"><span>Name</span><input class="inp" data-draft data-enter="stacknewprofile" data-key="new-profile-name"${off}></label>`;
  html += `<label class="fld"><span>Kind</span><select class="inp" data-chg="stackprofilekind" data-key="new-profile-kind"${off}>${options.join('')}</select></label>`;
  let drawn = '';
  for (const size of chosen.sizes) {
    if (size.holds === 'length') {
      html += `<label class="fld"><span>${esc(words(size.name))}</span><input class="inp" data-draft data-enter="stacknewprofile" data-new-profile-size="${esc(size.name)}" data-key="new-profile-size:${esc(size.name)}" placeholder="50 mm"${off}></label>`;
    } else {
      drawn += sizeEditors.get(size.holds).drafted(m, '', size, off);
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
// A profile something is made from is taken out only with another in its place: the dialog asks which.
ACT.stackprofiledelete = (button) => {
  const profile = listed(button.dataset.a);
  if (!profile) return;
  if (profile.used?.length) {
    C.manage.form.deleting = profile.id;
    renderManage();
    return;
  }
  manage('profile.delete', { profile: profile.id }, 'profile-edit');
};
ACT.stackprofiledeleteinstead = (button) => {
  const profile = listed(button.dataset.a);
  const instead = manageField(`profile-instead:${button.dataset.a}`)?.value;
  if (!profile || !instead) return;
  manage('profile.delete', { profile: profile.id, instead }, 'profile-edit', () => {
    if (C.manage?.form.deleting === profile.id) C.manage.form.deleting = null;
  });
};
ACT.stackprofilekeep = () => {
  C.manage.form.deleting = null;
  renderManage();
};
// A copy: the same shape, named as a type's copy is.
ACT.stackprofilecopy = (button) => {
  const profile = listed(button.dataset.a);
  if (profile?.shape) manage('profile.create', { profile: newId('PF'), name: `${profile.name} copy`, shape: profile.shape }, 'profile-edit');
};
// Another kind for a listed profile: its sizes drafted, then sent as its whole shape.
CHG.stackprofilekindof = (select) => {
  const m = C.manage;
  m.form.kindOf = { ...(m.form.kindOf ?? {}), [select.dataset.profile]: select.value };
  renderManage();
};
ACT.stackprofilekeepkind = (button) => {
  if (C.manage.form.kindOf) delete C.manage.form.kindOf[button.dataset.a];
  renderManage();
};
ACT.stackprofilerekind = (el) => {
  const id = el.dataset.profile;
  const profile = listed(id);
  const kind = profile && kindOf(C.manage, C.manage.form.kindOf?.[id]);
  if (!kind) return;
  const shape = { shape: kind.shape };
  for (const size of kind.sizes) {
    shape[size.name] = size.holds === 'length' ? manageField(`profile-rekind-size:${id}:${size.name}`).value : sizeEditors.get(size.holds).typed(C.manage, `kind:${id}`);
  }
  manage('profile.change', { profile: id, shape }, 'profile-edit', () => {
    if (C.manage?.form.kindOf) delete C.manage.form.kindOf[id];
    for (const size of kind.sizes) sizeEditors.get(size.holds)?.made?.(C.manage, `kind:${id}`);
  });
};
ACT.stackprofileletgo = (button) => letGo(button.dataset.a);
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
    shape[size.name] = size.holds === 'length' ? manageField(`new-profile-size:${size.name}`).value : sizeEditors.get(size.holds).typed(m, '');
  }
  manage('profile.create', { profile: newId('PF'), name: manageField('new-profile-name').value, shape }, 'new-profile', () => {
    for (const field of $$('#stack-manage [data-key="new-profile-name"], #stack-manage [data-new-profile-size]')) field.value = '';
    for (const size of kind.sizes) sizeEditors.get(size.holds)?.made?.(m, '');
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
// A claim taken or let go of on a listed profile: the dialog shows who holds it now.
register.logs({
  id: 'profiles',
  order: 20,
  entry: (entry) => {
    const m = C.manage;
    if (m?.which !== 'profiles' || !m.data) return;
    if (entry.claims.some((change) => m.data.profiles.some((profile) => profile.id === change.piece))) renderManage();
  },
});
/**
 * The Manage tab's Profiles panel, found by its ID and made by whichever tool asks for it first:
 * the Profiles button stands first in it, and a tool that works on what is made of profiles (the
 * Mullions dialog) puts its own button after, whatever order the tools register their ribbons in.
 * None where the ribbon has no Manage tab.
 */
function profilesPanel(config) {
  const manageTab = config.tabs.find((t) => t.id === 'man');
  if (!manageTab) return null;
  let panel = manageTab.panels.find((p) => p.id === 'profiles');
  if (!panel) {
    panel = { id: 'profiles', label: 'Profiles', items: [] };
    manageTab.panels.push(panel);
  }
  return panel;
}

register.ribbons({
  id: 'profiles',
  order: 87,
  ribbon: (config) => {
    profilesPanel(config)?.items.unshift(
      { label: 'Profiles', icon: 'props', act: 'stackprofiles', tip: 'The profiles of this model: the cross-sections its mullions and other swept members are made from, each a kind set by its sizes.', disabled: !C.model },
    );
  },
});

export { drawing, listed, profilesPanel, sizeEditors };
