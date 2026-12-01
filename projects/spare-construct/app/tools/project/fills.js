// Tool: the project's fill patterns, in a dialog (Manage, Fill patterns).

import { register } from '../../core/registry.js';
import { C } from '../../core/state.js';
import { openManage } from '../../core/dialogs.js';
import { capital } from '../../core/problems.js';

// --- The project's fill patterns (Manage, Fill patterns) ---
// What an area is filled with (construct-styles' FORMAT.md). A drafting pattern is fixed to the
// paper: the same printed size at every view scale, for cut faces and filled regions; a model
// pattern is fixed to the model, in real lengths laid on the face it covers, for surfaces such as
// brick courses and tiles. The server lists the project's table (`/fill-patterns`): each pattern's
// name, kind and number, whether the project made it, how many families of lines it has, and a
// swatch it drew with the code that draws the plan, so a swatch is what the pattern prints. A
// pattern is chosen by name where it is used: the Filled Region tool, a view's graphics rules, a
// material. The page works out nothing here and shows what the server says.

const KIND_WORDS = {
  drafting: 'Drafting: fixed to the paper, the same size at every scale.',
  model: 'Model: real lengths on the face it covers, moving and turning with the element.',
};

ACT.stackfills = () => openManage('fills');

/** One pattern: its swatch, its name, its kind and what it is made of. */
function row(pattern) {
  const made = pattern.solid ? 'solid fill' : `${pattern.families} ${pattern.families === 1 ? 'family' : 'families'} of lines`;
  const own = pattern.own ? 'the project’s own' : 'standard';
  return `<tr data-fill="${esc(pattern.name)}" data-fill-kind="${esc(pattern.kind)}">`
    + `<td class="fill-swatch" data-fill-swatch>${pattern.swatch}</td>`
    + `<td>${esc(capital(pattern.name))}</td>`
    + `<td data-fill-kind-words>${esc(capital(pattern.kind))}</td>`
    + `<td class="small faint">${esc(made)}, ${esc(own)}, number ${pattern.id}</td></tr>`;
}

function section(patterns, kind) {
  const list = patterns.filter((p) => p.kind === kind);
  let html = `<h3>${esc(capital(kind))} patterns</h3><p class="small muted">${esc(KIND_WORDS[kind])}</p>`;
  html += `<table class="props" data-fill-table="${kind}"><tbody>${list.map(row).join('')}</tbody></table>`;
  return html;
}

function fillsHtml(m) {
  const patterns = m.data.patterns;
  let html = '<p class="small muted">The fill patterns of this project. A material, a filled region and a view’s graphics rules name one of these.</p>';
  html += section(patterns, 'drafting');
  html += section(patterns, 'model');
  return html;
}

// What this tool plugs into the core with (core/registry.js; note A96-tool-architecture.md).
register.dialogs({
  id: 'fills',
  order: 60,
  title: 'Fill patterns',
  load: async (base, get) => ({ patterns: await get(`${base}/fill-patterns`) }),
  html: (m) => fillsHtml(m),
});
register.ribbons({
  id: 'fills',
  order: 80,
  ribbon: (config) => {
    config.tabs.find((t) => t.id === 'man')?.panels.push({
      label: 'Fill patterns',
      items: [
        { label: 'Fill patterns', icon: 'props', act: 'stackfills', tip: 'The fill patterns of this project: drafting patterns fixed to the paper for cut faces and filled regions, and model patterns in real lengths for surfaces.', disabled: !C.model },
      ],
    });
  },
});
