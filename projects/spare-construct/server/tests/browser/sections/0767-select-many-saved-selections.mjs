console.log('\n   Select many: saved selections');
// Covers: app/tools/project/selections.js app/core/parameters.js app/core/selection.js app/core/dialogs.js
//   crates/construct-selections/ crates/construct-api/src/cloud/selections.rs crates/construct-regen/src/parameters.rs
// On the select deck (A234; 01-the-page.md section 4, line 7, read in the real program on 11 Dec):
// Manage > Selection's Save is greyed while nothing is chosen and Load while nothing is saved; the
// Multi-Select tab's Selection panel reads Filter, Save, Load, Edit. Save Selection's OK is greyed
// until a name is typed; saved, Ben's page has it too. Retrieve Filters picks nothing at first and
// chooses the two walls again. A name already saved asks to replace: No goes back with the name
// highlighted, Yes keeps the same saved selection with what is chosen now; Load adds its members to
// what is chosen, as the real one does. Edit Filters renames and
// deletes it (each at once, back in Edit Filters), and an undo brings it back.
const ssTab = async (label) => {
  await anna.locator('#ribbon [role="tab"]', { hasText: label }).first().click();
};
const ssManage = async () => {
  await ssTab('Manage');
  await anna.waitForSelector('#ribbon [data-act="stackselectionload"]', { state: 'visible', timeout: 5000 });
};
const ssGreyed = (act) =>
  anna.locator(`#ribbon [data-act="${act}"]`).first().evaluate((b) => b.disabled || b.getAttribute('aria-disabled') === 'true');
const ssClosed = () => anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 });
const ssTitle = () => anna.evaluate(() => document.getElementById('dlg-h')?.textContent ?? '');
const ssRows = (selector) => anna.evaluate((s) => [...document.querySelectorAll(`${s} [data-selection-name]`)].map((b) => `${b.dataset.selectionName}${b.getAttribute('aria-selected') === 'true' ? ' (picked)' : ''}`), selector);
// Load on the ribbon shown, can be pressed (n = 1) or greyed (n = 0): it waits for the list read after a change.
const ssLoaded = (page, n) => page.waitForFunction((count) => document.querySelectorAll('#ribbon [data-act="stackselectionload"]').length > 0 && [...document.querySelectorAll('#ribbon [data-act="stackselectionload"]')].every((b) => (count ? !b.disabled : b.disabled)), n, { timeout: 15000 });

await smWaitChosen(anna, [], 'nothing is chosen at the start');
await ssManage();
check(await ssGreyed('stackselectionsave'), 'Manage > Selection: Save is greyed while nothing is chosen');
check(await ssGreyed('stackselectionload'), 'and Load while nothing is saved');
check(!(await ssGreyed('stackselectionedit')), 'Edit is not');
const ssPanels = await anna.evaluate(() => [...document.querySelectorAll('#ribbon [data-act="stackselectionsave"], #ribbon [data-act="warnlist"]')].map((b) => b.dataset.act));
check(ssPanels.join(',') === 'stackselectionsave,warnlist', `the Selection panel comes before Inquiry, as on the real Manage tab (${ssPanels})`);

await smClick(anna, smOnB);
await smClick(anna, smOn['W-sa'], 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'two walls chosen');
await ssTab('Multi-Select');
await anna.waitForSelector('#ribbon [data-act="stackselectionsave"]', { state: 'visible', timeout: 5000 });
const ssOrder = await anna.evaluate(() =>
  [...document.querySelectorAll('#ribbon [data-act]')].map((b) => b.dataset.act).filter((act) => ['stackselectionfilterdialog', 'stackselectionsave', 'stackselectionload', 'stackselectionedit'].includes(act)),
);
check(ssOrder.join(',') === 'stackselectionfilterdialog,stackselectionsave,stackselectionload,stackselectionedit', `the Multi-Select tab's Selection panel reads Filter, Save, Load, Edit (${ssOrder})`);

// Save Selection: OK greyed until a name is typed; spaces alone are no name.
await anna.click('#ribbon [data-act="stackselectionsave"]');
await anna.waitForSelector('#stack-manage [data-selection-save-name]', { timeout: 5000 });
check((await ssTitle()) === 'Save Selection', 'Save opens Save Selection');
const ssOk = () => anna.locator('#dlg .dlg-f [data-act="stackselectionsaveok"]').evaluate((b) => b.disabled);
check(await ssOk(), 'its OK is greyed with no name');
await anna.fill('#stack-manage [data-selection-save-name]', '   ');
check(await ssOk(), 'and with spaces alone');
await anna.fill('#stack-manage [data-selection-save-name]', '  Two walls ');
check(!(await ssOk()), 'a name lets OK be pressed');
await anna.click('#dlg .dlg-f [data-act="stackselectionsaveok"]');
await ssClosed();
await ssLoaded(anna, 1);
pass('OK saves it: Load can be pressed now');
await ben.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).first().click();
await ssLoaded(ben, 1);
pass("and on Ben's page too: a saved selection is the model's");

// Retrieve Filters: none picked at first; OK chooses the two walls again.
await anna.keyboard.press('Escape'); // lets go of one or many, as in the real program
await smWaitChosen(anna, [], 'Esc lets go of them');
await ssManage();
await anna.click('#ribbon [data-act="stackselectionload"]');
await anna.waitForSelector('#stack-manage [data-selection-name]', { timeout: 10000 });
check((await ssTitle()) === 'Retrieve Filters', 'Load opens Retrieve Filters');
check((await ssRows('#stack-manage')).join(', ') === 'Two walls', `it lists the saved selection by its name, trimmed, none picked (${await ssRows('#stack-manage')})`);
await anna.click('#stack-manage [data-selection-name="Two walls"]');
check((await ssRows('#stack-manage')).join(', ') === 'Two walls (picked)', 'a press picks it');
await anna.click('#dlg .dlg-f [data-act="stackselectionloadok"]');
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'OK chooses its two walls again');

// The same name with one wall chosen: the real program's question. No goes back, the name highlighted.
await smClick(anna, smOnB);
await smWaitChosen(anna, ['W-sb'], 'one wall chosen');
await ssManage();
await anna.click('#ribbon [data-act="stackselectionsave"]');
await anna.waitForSelector('#stack-manage [data-selection-save-name]', { timeout: 5000 });
await anna.fill('#stack-manage [data-selection-save-name]', 'Two walls');
await anna.click('#dlg .dlg-f [data-act="stackselectionsaveok"]');
await anna.waitForSelector('#stack-manage [data-selection-replace]', { timeout: 5000 });
check((await ssTitle()) === 'Selection Filter Already Exists', 'a name already saved asks, in Selection Filter Already Exists');
check(
  (await anna.locator('#stack-manage [data-selection-replace]').textContent()) === 'A selection filter with this name already exists. Do you want to replace it with this selection?',
  'in the real words',
);
await anna.click('#dlg .dlg-f [data-act="stackselectionreplaceno"]');
await anna.waitForSelector('#stack-manage [data-selection-save-name]', { timeout: 5000 });
await anna.waitForFunction(() => {
  const input = document.querySelector('#stack-manage [data-selection-save-name]');
  return input && document.activeElement === input && input.selectionStart === 0 && input.selectionEnd === input.value.length;
}, null, { timeout: 5000 });
check((await anna.locator('#stack-manage [data-selection-save-name]').inputValue()) === 'Two walls', 'No goes back to Save Selection with the name kept and highlighted');
await anna.click('#dlg .dlg-f [data-act="stackselectionsaveok"]');
await anna.waitForSelector('#stack-manage [data-selection-replace]', { timeout: 5000 });
await anna.click('#dlg .dlg-f [data-act="stackselectionreplaceyes"]');
await ssClosed();
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps?.undo?.cmd === 'selection.set', null, { timeout: 15000 });
pass('Yes replaces its members: one step, selection.set, on the same saved selection');
await smClick(anna, smOn['W-sc']);
await smWaitChosen(anna, ['W-sc'], 'another wall chosen');
await ssManage();
await anna.click('#ribbon [data-act="stackselectionload"]');
await anna.waitForSelector('#stack-manage [data-selection-name]', { timeout: 10000 });
check((await ssRows('#stack-manage')).join(', ') === 'Two walls', 'still one saved selection, by that name');
await anna.click('#dlg .dlg-f [data-act="stackselectionloadok"]');
await ssClosed();
await smWaitChosen(anna, ['W-sc'], 'OK with none picked closes and changes nothing');
await ssManage();
await anna.click('#ribbon [data-act="stackselectionload"]');
await anna.waitForSelector('#stack-manage [data-selection-name]', { timeout: 10000 });
await anna.click('#stack-manage [data-selection-name="Two walls"]');
await anna.click('#dlg .dlg-f [data-act="stackselectionloadok"]');
await smWaitChosen(anna, ['W-sb', 'W-sc'], 'with it picked, OK adds its one wall now to what is chosen');
await anna.keyboard.press('Escape'); // lets go of one or many, as in the real program
await smWaitChosen(anna, [], 'nothing chosen');

// Edit Filters: Rename and Delete greyed until one is picked; each applies at once, back in Edit Filters.
await ssManage();
await anna.click('#ribbon [data-act="stackselectionedit"]');
await anna.waitForSelector('#stack-manage [data-selection-edit] [data-selection-name]', { timeout: 10000 });
check((await ssTitle()) === 'Edit Filters', 'Edit opens Edit Filters');
check(
  await anna.evaluate(() => document.querySelector('#stack-manage [data-selection-edit] [role="treeitem"]')?.textContent === 'Selection Filters'),
  'its saved selections are under Selection Filters',
);
const ssEditOff = () =>
  anna.evaluate(() => ['stackselectionrename', 'stackselectiondelete'].map((act) => document.querySelector(`#stack-manage [data-act="${act}"]`)?.disabled));
check((await ssEditOff()).join(',') === 'true,true', 'Rename and Delete are greyed until one is picked');
await anna.click('#stack-manage [data-selection-name="Two walls"]');
check((await ssEditOff()).join(',') === 'false,false', 'and can be pressed once it is');
await anna.click('#stack-manage [data-act="stackselectionrename"]');
await anna.waitForSelector('#stack-manage [data-selection-rename-new]', { timeout: 5000 });
check((await ssTitle()) === 'Rename', 'Rename... opens Rename');
check(
  await anna.evaluate(() => {
    const previous = document.querySelector('#stack-manage [data-selection-rename-previous]');
    const next = document.querySelector('#stack-manage [data-selection-rename-new]');
    return previous.disabled && previous.value === 'Two walls' && next.value === 'Two walls';
  }),
  'Previous holds the name, greyed, and New holds it to change',
);
await anna.fill('#stack-manage [data-selection-rename-new]', 'Walls');
await anna.click('#dlg .dlg-f [data-act="stackselectionrenameok"]');
await anna.waitForSelector('#stack-manage [data-selection-edit] [data-selection-name="Walls"]', { timeout: 15000 });
pass('OK renames it at once, back in Edit Filters');
await anna.click('#stack-manage [data-selection-name="Walls"]');
await anna.click('#stack-manage [data-act="stackselectiondelete"]');
await anna.waitForSelector('#stack-manage [data-selection-delete]', { timeout: 5000 });
check((await ssTitle()) === 'Delete Filter', 'Delete asks, in Delete Filter');
check((await anna.locator('#stack-manage [data-selection-delete]').textContent()) === 'Are you sure you want to delete the filter Walls?', 'in the real words');
await anna.click('#dlg .dlg-f [data-act="stackselectionbacktoedit"]');
await anna.waitForSelector('#stack-manage [data-selection-edit] [data-selection-name="Walls"]', { timeout: 5000 });
pass('No keeps it, back in Edit Filters');
await anna.click('#stack-manage [data-selection-name="Walls"]');
await anna.click('#stack-manage [data-act="stackselectiondelete"]');
await anna.waitForSelector('#stack-manage [data-selection-delete]', { timeout: 5000 });
await anna.click('#dlg .dlg-f [data-act="stackselectiondeleteyes"]');
await anna.waitForSelector('#stack-manage [data-selection-edit] [data-selection-none]', { timeout: 15000 });
pass('Yes deletes it at once: Edit Filters lists none');
await anna.click('#dlg .dlg-f [data-act="dgclose"]');
await ssClosed();
await ssLoaded(anna, 0);
pass('and Load is greyed again');
await ssLoaded(ben, 0);
pass("on Ben's page too");

// An undo brings it back, as any edit.
await anna.waitForFunction(() => window.spare.pending.length === 0 && window.spare.steps?.undo?.cmd === 'selection.delete', null, { timeout: 15000 });
await anna.evaluate(() => ACT.stackundo());
await ssLoaded(anna, 1);
await ssManage();
await anna.click('#ribbon [data-act="stackselectionload"]');
await anna.waitForSelector('#stack-manage [data-selection-name]', { timeout: 10000 });
check((await ssRows('#stack-manage')).join(', ') === 'Walls', 'an undo brings the saved selection back, renamed as it was');
await anna.click('#dlg .dlg-f [data-act="dgclose"]');
await ssClosed();
check((await smChosen(ben)).length === 0, "Ben's page chooses nothing of Anna's");
