console.log('\n   Select many: IDs of Selection and Select by ID');
// Covers: app/tools/project/ids.js app/core/selection.js app/core/dialogs.js app/core/registry.js
// On the select deck, Manage > Inquiry's IDs of Selection is greyed while nothing is chosen. With two
// walls chosen it shows their IDs, apart by semicolons. Select by ID chooses a wall on the deck and
// one on another level, typed apart by a semicolon; an ID no element has is named in the dialog and
// nothing is chosen; nothing typed is refused the same way. Ben's page chooses nothing of all this.
const idTab = async () => {
  await anna.locator('#ribbon [role="tab"]', { hasText: 'Manage' }).first().click();
  await anna.waitForSelector('#ribbon [data-act="stackselectbyid"]', { state: 'visible', timeout: 5000 }).catch(() => {});
};
const idTyped = async (text) => {
  await idTab();
  await anna.click('#ribbon [data-act="stackselectbyid"]');
  await anna.waitForSelector('#stack-manage [data-select-by-id]', { timeout: 5000 });
  await anna.fill('#stack-manage [data-select-by-id]', text);
};

await smWaitChosen(anna, [], 'nothing is chosen at the start');
await idTab();
check(await anna.locator('#ribbon [data-act="stackidsofselection"]').first().evaluate((b) => b.disabled || b.getAttribute('aria-disabled') === 'true'), 'IDs of Selection is greyed while nothing is chosen');

await smClick(anna, smOnB);
await smClick(anna, smOn['W-sa'], 'Control');
await smWaitChosen(anna, ['W-sa', 'W-sb'], 'two walls chosen');
await idTab();
await anna.click('#ribbon [data-act="stackidsofselection"]');
await anna.waitForSelector('#stack-manage [data-ids-of-selection]', { timeout: 5000 });
const idShown = await anna.locator('#stack-manage [data-ids-of-selection]').inputValue();
check(idShown.split('; ').sort().join(', ') === 'W-sa, W-sb', `IDs of Selection shows both walls' IDs, apart by semicolons (${idShown})`);
check(await anna.evaluate(() => document.querySelector('#dlg')?.textContent.includes('IDs of Selection')), 'in a dialog named IDs of Selection');
await anna.click('#dlg .dlg-f [data-act="dgclose"]');
await anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 }).catch(() => {});
await anna.click('#pv-side [data-act="deselect"]');
await smWaitChosen(anna, [], 'Deselect all lets go of them');

// An ID no element has: named, nothing chosen.
await idTyped('W-sa; W-nowhere');
await anna.click('#dlg .dlg-f [data-act="stackselectbyidok"]');
await anna.waitForSelector('#stack-manage [data-select-by-id-error]', { timeout: 10000 }).catch(() => {});
const idError = (await anna.locator('#stack-manage [data-select-by-id-error]').textContent().catch(() => '')) ?? '';
check(idError.includes('W-nowhere') && !idError.includes('W-sa;'), `an ID no element has is named (${idError})`);
await smWaitChosen(anna, [], 'and nothing is chosen');
check((await anna.locator('#stack-manage [data-select-by-id]').inputValue()) === 'W-sa; W-nowhere', 'the IDs typed stay in the field');
await anna.fill('#stack-manage [data-select-by-id]', '  ');
await anna.press('#stack-manage [data-select-by-id]', 'Enter');
await anna.waitForFunction(() => /Type the IDs/.test(document.querySelector('#stack-manage [data-select-by-id-error]')?.textContent ?? ''), null, { timeout: 5000 }).catch(() => {});
check(/Type the IDs/.test((await anna.locator('#stack-manage [data-select-by-id-error]').textContent().catch(() => '')) ?? ''), 'nothing typed is refused, Enter doing what OK does');
await anna.click('#dlg .dlg-f [data-act="dgclose"]');
await anna.waitForSelector('#dlg', { state: 'hidden', timeout: 5000 }).catch(() => {});

// A wall on the deck and one on another level.
check(!(await anna.evaluate((id) => window.spare.elements.has(id), smAway)), `${smAway} is on another level: the page does not hold it`);
await idTyped(`W-sb; ${smAway}`);
await anna.click('#dlg .dlg-f [data-act="stackselectbyidok"]');
await smWaitChosen(anna, ['W-sb', smAway], 'Select by ID chooses both, the one on another level too');
check(await anna.evaluate(() => !document.getElementById('dlg') || document.getElementById('dlg').hidden || getComputedStyle(document.getElementById('dlg')).display === 'none'), 'and closes its dialog');
await anna.click('#pv-side [data-act="deselect"]');
await smWaitChosen(anna, [], 'nothing chosen again');
check((await smChosen(ben)).length === 0, "Ben's page chooses nothing of Anna's");
