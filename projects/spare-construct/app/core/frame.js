// The demo's frame, with the sample taken out of what is connected. The ribbon is the page's own
// (core/ribbon.js): none of the demo's sample ribbon is shown.

import { late } from './late.js';
import { entries } from './registry.js';
import { C, NOT_YET, planName, say } from './state.js';
import { LIVE_SCREENS, WORKS } from './works.js';
import { drawBrowser } from './browser.js';
import { letGo } from './channel.js';
import { liveRibbon } from './ribbon.js';
import { drawOptionsBar } from './options-bar.js';
import { clearProblems, watchHeldControls } from './problems.js';
import { drawPlan, plan } from './plan.js';
import { takeOverNavigation } from './nav2d.js';
import { listenForShortcuts } from './shortcuts.js';
import { deleteChosen, followSelect } from './selection.js';
import { threeD } from './viewport3d.js';

// --- The demo's frame, with the sample taken out of what's connected ---

function takeOverTheFrame() {
  VIEWS.l1 = { name: 'Level 1 plan', kind: 'Floor plan', sc: '1:100' };
  VIEWS.l2 = { name: 'Level 2 plan', kind: 'Floor plan', sc: '1:100' };
  VB.l1 = [-2500, -2500, 17000, 13000];
  VB.l2 = VB.l1;
  FLOORV.splice(0, FLOORV.length, 'l1', 'l2');
  HOMEV.architecture = 'l1';
  // The disciplines that registered are connected (register.disciplines): Architecture to the
  // project, Workshop building its parts with the geometry kernel in the browser.
  for (const discipline of DISCS) discipline[4] = entries('disciplines').some((entry) => entry.id === discipline[0]) ? 1 : 0;
  renderDisc();
  for (const side of $$('#props-host .side')) side.remove();
  S.view = 'l1';
  S.sel = null;
  OPEN.splice(0, OPEN.length, curView());
  history.replaceState(null, '', `#${curView()}`);
  S.units = 'mm';
  BOPEN.clear();
  for (const open of ['Projects', 'Views', 'Warnings', 'Schedules', 'Project files', 'Linked models']) BOPEN.add(open);

  document.addEventListener(
    'click',
    (event) => {
      const button = event.target.closest('[data-act]');
      const act = button?.dataset.act;
      if (act && !WORKS.has(act) && !act.startsWith('stack')) {
        event.stopPropagation();
        event.preventDefault();
        say(NOT_YET);
      }
    },
    true,
  );
  openPalette = () => say(NOT_YET);
  headerView = () => {
    const name = S.screen === 'plan' ? planName() : viewName(S.screen);
    $('#h-view').textContent = name || '';
    document.title = `Spare Construct: ${name || ''}`;
  };
  statusBar = () => {
    const last = C.latencies.at(-1);
    const waiting = C.pending.length ? `${C.pending.length} waiting · ` : '';
    const checks = C.checked ? `${C.checked} shapes checked · ` : '';
    const speed = last === undefined ? '' : `Last edit from someone else: ${last} ms · `;
    $('#status-r').innerHTML = `${late.warningsCount()}<span id="st-log" class="mono">${esc(waiting + checks + speed)}Edit ${C.head}</span>`;
  };
  renderBrowser = drawBrowser;

  ribbonCfg = liveRibbon;
  // The options bar under the ribbon follows it: drawn each time the ribbon is (core/options-bar.js).
  const demoRibbon = renderRibbon;
  renderRibbon = () => {
    demoRibbon();
    drawOptionsBar();
  };

  const demoSelect = select;
  select = (id) => {
    if (S.sel && S.sel !== id) letGo(S.sel);
    clearProblems(/^(param:|element-type)/);
    followSelect(id);
    demoSelect(id);
  };

  const demoView = ACT.view;
  ACT.view = (button) => {
    if (FLOORV.includes(button.dataset.a)) {
      C.planLevel = null;
      late.leaveView();
      demoView(button);
    } else say(NOT_YET);
  };
  ACT.account = account;
  // The wheel, the middle button, a pinch, the zoom buttons and the zoom shortcuts in every 2D view,
  // each tab its own place; and the two-letter shortcuts every command registers (register.shortcuts).
  takeOverNavigation();
  listenForShortcuts();
  // The demo's Ctrl+Z and Ctrl+Y, and its command palette, call these.
  ACT.undo = () => ACT.stackundo();
  ACT.redo = () => ACT.stackredo();

  // a discipline whose view is its own page (Workshop's) keeps the demo's way of opening it
  const framePlan = R.plan;
  R.plan = () => (FRAMEV[S.view] ? framePlan() : plan());
  R['3d'] = threeD;
  for (const [screen] of SCREENS) {
    if (!LIVE_SCREENS.includes(screen)) {
      R[screen] = () => {
        $(`#sc-${screen}`).innerHTML = `<p class="pad faint stack-later">${esc(NOT_YET)}</p>`;
      };
    }
  }

  $('.crumb').innerHTML =
    `<label class="sr" for="stack-hub">Hub</label>` +
    `<select id="stack-hub" class="inp stack-hub" data-chg="stackhub"></select>` +
    `<span aria-hidden="true">/</span><b id="stack-project"></b>` +
    `<span aria-hidden="true">/</span><span class="t" id="h-view"></span>`;
  const team = $('#b-team');
  team.dataset.act = 'account';
  team.setAttribute('aria-label', 'Your account');
  $('#saved').innerHTML = '';

  document.addEventListener('keydown', (event) => {
    // More than one chosen: all of them, in one step (core/selection.js).
    if (event.key === 'Delete' && !event.target.closest('input,textarea,select')) deleteChosen();
  });
  setInterval(drawPlan, 1000); // claims run out by themselves
  watchHeldControls();
}

function account() {
  // What the tools add (register.accountParts), such as the change of one's own password.
  const parts = entries('accountParts').map((part) => part.html()).join('');
  const body = `<p>Signed in as <b>${esc(C.me.person.name)}</b>.</p>${parts}`;
  const foot = `<button class="btn pri" data-act="stacksignout">Sign out</button>`;
  openDlg('Your account', body, foot);
}

ACT.stacksignout = async () => {
  await fetch('/auth/logout', { method: 'POST' });
  location.reload();
};

function setStatus(text, live) {
  const box = $('#saved');
  box.textContent = text;
  box.dataset.state = live ? 'live' : 'down';
}

/** Workshop's page finds its way into the open model (`spare.workshop`) once, as it loads. This page's
 *  code is a module, which runs once the document has been read: a Workshop frame the demo's start
 *  opened (a reload on Workshop's view) can have loaded before it and found none. Such a frame is
 *  loaded again, so it finds it, as it always did when this page was one script run as the
 *  document was read. A frame still loading finds it by itself. */
function reloadEarlyFrame() {
  const frame = $('#sc-workshop iframe');
  let early = false;
  try {
    early = Boolean(frame?.contentWindow?.WorkshopFrame);
  } catch {
    early = false;
  }
  if (early) frame.contentWindow.location.reload();
}

export { reloadEarlyFrame, setStatus, takeOverTheFrame };
