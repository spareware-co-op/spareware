console.log('\n   Select many: edit a saved selection');
// Covers: app/tools/project/selection-edit.js app/tools/project/selections.js app/core/plan.js app/core/registry.js
//   crates/construct-selections/ crates/construct-api/src/cloud/selections.rs
// On the select deck (A234b; 01-the-page.md section 4, line 7, read in the real program on 11 Dec):
// Edit Filters' Edit..., greyed until a saved selection is picked, opens the Edit Selection Set tab
// (Modify; Add to Selection, Remove from Selection; Finish Selection, Cancel Selection) with Add on,
// the set's members drawn as usual and the rest greyed. A click adds, or takes out, at once and
// chooses nothing; Remove is greyed with no members. Cancel drops the changes and Finish keeps them,
// both back in Edit Filters; every member can go and the set stays; an undo takes Finish back. Under
// Modify a click chooses as usual. Ben's page has none of it.
const seTab = () => anna.locator('#ribbon [role="tab"]', { hasText: 'Edit Selection Set' });
const seButton = (act) => anna.locator(`#ribbon [data-act="${act}"]`).first();
const seLook = (act) =>
  seButton(act).evaluate((b) => `${b.getAttribute('aria-pressed') === 'true' ? 'on' : 'off'}${b.disabled || b.getAttribute('aria-disabled') === 'true' ? ', greyed' : ''}`);
const seGreyed = (ids) =>
  anna.evaluate((list) => list.filter((id) => document.querySelector(`#pv-canvas g.element[data-id="${id}"]`)?.classList.contains('sel-set-out')), ids);
const seDeck = ['W-sa', 'W-sb', 'W-sc'];
const seWaitGreyed = async (want, what) => {
  await anna.waitForFunction(
    ([list, greyed]) =>
      list.filter((id) => document.querySelector(`#pv-canvas g.element[data-id="${id}"]`)?.classList.contains('sel-set-out')).join() === greyed.join(),
    [seDeck, want],
    { timeout: 10000 },
  );
  pass(what);
};
const seManage = async () => {
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).first().click();
  await anna.waitForSelector('#ribbon [data-act="stackselectionedit"]', { state: 'visible', timeout: 5000 });
};
const seEditFilters = async () => {
  await seManage();
  await anna.click('#ribbon [data-act="stackselectionedit"]');
  await anna.waitForSelector('#stack-manage [data-selection-edit] [data-selection-name="Edit me"]', { timeout: 10000 });
};
const seEnter = async () => {
  await seEditFilters();
  await anna.click('#stack-manage [data-selection-name="Edit me"]');
  await anna.click('#stack-manage [data-act="stackselectionsetedit"]');
  await anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 });
  await anna.waitForSelector('#ribbon [data-act="stackselectionsetadd"]', { state: 'visible', timeout: 5000 });
};
const seBackInEditFilters = async () => {
  await anna.waitForSelector('#stack-manage [data-selection-edit]', { timeout: 10000 });
  check((await anna.evaluate(() => document.getElementById('dlg-h')?.textContent)) === 'Edit Filters', 'back in Edit Filters');
  await anna.click('#dlg .dlg-f [data-act="dgclose"]');
  await anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 });
};
const seLoaded = async (want, what) => {
  await seManage();
  await anna.click('#ribbon [data-act="stackselectionload"]');
  await anna.waitForSelector('#stack-manage [data-selection-name="Edit me"]', { timeout: 10000 });
  await anna.click('#stack-manage [data-selection-name="Edit me"]');
  await anna.click('#dlg .dlg-f [data-act="stackselectionloadok"]');
  await smWaitChosen(anna, want, what);
  await anna.keyboard.press('Escape'); // lets go of one or many, as in the real program
  await smWaitChosen(anna, [], 'and let go of');
};

// A saved selection of one wall to edit.
await smWaitChosen(anna, [], 'nothing is chosen at the start');
await smClick(anna, smOnB);
await smWaitChosen(anna, ['W-sb'], 'one wall chosen');
await seManage();
await anna.click('#ribbon [data-act="stackselectionsave"]');
await anna.waitForSelector('#stack-manage [data-selection-save-name]', { timeout: 5000 });
await anna.fill('#stack-manage [data-selection-save-name]', 'Edit me');
await anna.click('#dlg .dlg-f [data-act="stackselectionsaveok"]');
await anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 });
await anna.keyboard.press('Escape'); // lets go of one or many, as in the real program
await smWaitChosen(anna, [], 'saved as Edit me, and let go of');

// Edit... is greyed until one is picked; it opens the mode's tab, Add on.
await seEditFilters();
check(await anna.locator('#stack-manage [data-act="stackselectionsetedit"]').evaluate((b) => b.disabled), 'Edit... is greyed until a saved selection is picked');
await anna.click('#stack-manage [data-selection-name="Edit me"]');
check(!(await anna.locator('#stack-manage [data-act="stackselectionsetedit"]').evaluate((b) => b.disabled)), 'and can be pressed once one is');
const seOrder = await anna.evaluate(() => [...document.querySelectorAll('#stack-manage .pick-buttons .btn')].map((b) => b.textContent).join(', '));
check(seOrder === 'Edit..., Rename..., Delete', `beside the list: Edit..., Rename..., Delete (${seOrder})`);
await anna.click('#stack-manage [data-act="stackselectionsetedit"]');
await anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 });
await anna.waitForSelector('#ribbon [data-act="stackselectionsetadd"]', { state: 'visible', timeout: 5000 });
check((await seTab().count()) === 1 && (await seTab().first().getAttribute('aria-selected')) === 'true', 'Edit... closes Edit Filters and opens the Edit Selection Set tab');
const seActs = await anna.evaluate(() => [...document.querySelectorAll('#ribbon [data-act^="stackselectionset"]')].map((b) => b.dataset.act.replace('stackselectionset', '')).join(', '));
check(seActs === 'modify, add, remove, finish, cancel', `its buttons: Modify, Add to Selection, Remove from Selection, Finish Selection, Cancel Selection (${seActs})`);
check((await seLook('stackselectionsetadd')) === 'on' && (await seLook('stackselectionsetmodify')) === 'off', 'Add to Selection is on');
check((await seLook('stackselectionsetremove')) === 'off', 'Remove from Selection can be pressed: the set has a member');
await seWaitGreyed(['W-sa', 'W-sc'], 'its member is drawn as usual and the other walls greyed');
check((await anna.locator('#hint').textContent()) === 'Click an element to add it to Edit me.', 'the line under the ribbon says what a click does');

// Add, then Remove: at once, and nothing chosen.
await smClick(anna, smOn['W-sa']);
await seWaitGreyed(['W-sc'], 'a click adds a wall: drawn as usual at once');
check((await smChosen(anna)).length === 0, 'and chooses nothing');
await seButton('stackselectionsetremove').click();
check((await seLook('stackselectionsetremove')) === 'on' && (await seLook('stackselectionsetadd')) === 'off', 'Remove from Selection is on');
check((await anna.locator('#hint').textContent()) === 'Click an element to take it out of Edit me.', 'and the line says so');
await smClick(anna, smOnB);
await seWaitGreyed(['W-sb', 'W-sc'], 'a click takes a wall out: greyed at once');
await smClick(anna, smOn['W-sa']);
await seWaitGreyed(seDeck, 'Remove stays on for the next click');
check((await seLook('stackselectionsetremove')) === 'on, greyed', 'with no members left, Remove is greyed');

// Cancel drops it all.
await seButton('stackselectionsetcancel').click();
await seBackInEditFilters();
check((await seTab().count()) === 0, 'Cancel Selection ends the mode');
check((await seGreyed(seDeck)).length === 0, 'and nothing is greyed');
await seLoaded(['W-sb'], 'the saved selection is as it was');

// Finish keeps the changes: one step, undone as any edit is.
await seEnter();
await smClick(anna, smOn['W-sc']);
await seWaitGreyed(['W-sa'], 'a wall added');
await seButton('stackselectionsetfinish').click();
await seBackInEditFilters();
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps?.undo?.cmd === 'selection.set', null, { timeout: 15000 });
pass('Finish Selection keeps it: one step, selection.set');
await seLoaded(['W-sb', 'W-sc'], 'Load chooses both walls now');

// Every member can go, and the set stays.
await seEnter();
await seButton('stackselectionsetremove').click();
await smClick(anna, smOnB);
await smClick(anna, smOn['W-sc']);
await seWaitGreyed(seDeck, 'both walls taken out');
await seButton('stackselectionsetfinish').click();
await seBackInEditFilters();
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps?.undo?.cmd === 'selection.set', null, { timeout: 15000 });
await seManage();
await anna.click('#ribbon [data-act="stackselectionload"]');
await anna.waitForSelector('#stack-manage [data-selection-name="Edit me"]', { timeout: 10000 });
pass('with no members, Edit me is still listed by Load');
await anna.click('#stack-manage [data-selection-name="Edit me"]');
await anna.click('#dlg .dlg-f [data-act="stackselectionloadok"]');
await anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 });
await smWaitChosen(anna, [], 'and loading it chooses nothing');
await anna.evaluate(() => ACT.stackundo());
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps?.redo, null, { timeout: 15000 });
await seLoaded(['W-sb', 'W-sc'], 'an undo gives it its two walls back');

// Under Modify, a click chooses as usual and leaves the set as it is.
await seEnter();
await seButton('stackselectionsetmodify').click();
check((await seLook('stackselectionsetmodify')) === 'on' && (await seLook('stackselectionsetadd')) === 'off', 'Modify turns Add off');
await smClick(anna, smOn['W-sa']);
await smWaitChosen(anna, ['W-sa'], 'under Modify a click chooses the wall');
check((await seTab().count()) === 1, 'still in the mode');
await seTab().first().click(); // the chosen wall's own tab may be in front
await seButton('stackselectionsetcancel').click();
await seBackInEditFilters();
await anna.keyboard.press('Escape'); // lets go of one or many, as in the real program
await smWaitChosen(anna, [], 'let go of');
await seLoaded(['W-sb', 'W-sc'], 'and the saved selection is unchanged');
check((await ben.locator('#ribbon [role="tab"]', { hasText: 'Edit Selection Set' }).count()) === 0, "Ben's page never had the mode's tab");
