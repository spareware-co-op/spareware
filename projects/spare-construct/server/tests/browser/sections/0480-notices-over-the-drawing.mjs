console.log('\n   Notices over the drawing');
// Covers: app/core/problems.js app/core/dialogs.js app/tools/architecture/curtain.js
//   crates/construct-curtain/ crates/construct-api/src/cloud/curtains.rs
//   crates/construct-regen/src/curtains.rs crates/construct-regen/src/curtain_plan.rs
// A notice the page shows (a toast) never takes a click meant for the drawing under it: the click
// lands on the element, and only a link or a button inside the notice takes clicks itself. One of
// these toasts took Anna's click on a curtain wall for days before it was found.
const noticeSpot = await anna.evaluate(() => {
  const view = document.querySelector('#pv-canvas').getBoundingClientRect();
  for (const body of document.querySelectorAll('#pv-canvas g.element[data-id] .body')) {
    const r = body.getBoundingClientRect();
    const [x, y] = [r.x + r.width / 2, r.y + r.height / 2];
    const inside = x > view.x + 60 && x < view.right - 60 && y > view.y + 60 && y < view.bottom - 60;
    if (inside && document.elementFromPoint(x, y)?.closest('g.element')?.dataset.id === body.closest('g.element').dataset.id) {
      return { id: body.closest('g.element').dataset.id, x, y };
    }
  }
  return null;
});
check(noticeSpot !== null, 'an element stands in the open plan with nothing over its middle');
await anna.locator('#pv-canvas').click({ position: { x: 5, y: 5 } });
await anna.waitForFunction(() => !S.sel);
// The notice is put over the element's middle, as the page shows it over the plan's lower middle.
const noticeOver = await anna.evaluate(
  ([x, y]) => {
    toast('<a href="#notice-link">A link in the notice</a> and some words over the drawing.');
    const note = document.getElementById('toast');
    note.style.bottom = 'auto';
    note.style.top = `${y - 14}px`;
    note.style.left = `${x}px`;
    const r = note.getBoundingClientRect();
    const hit = document.elementFromPoint(x, y);
    return {
      covers: r.x < x && x < r.right && r.y < y && y < r.bottom,
      hitsNotice: note.contains(hit),
      link: getComputedStyle(note.querySelector('a')).pointerEvents,
    };
  },
  [noticeSpot.x, noticeSpot.y],
);
check(noticeOver.covers && !noticeOver.hitsNotice, 'a notice over the drawing lets the pointer through to what is under it');
check(noticeOver.link === 'auto', 'a link inside the notice still takes clicks');
await anna.mouse.click(noticeSpot.x, noticeSpot.y);
await anna.waitForFunction((id) => S.sel === id, noticeSpot.id);
pass('a click on an element under a notice selects the element');
await anna.evaluate(() => {
  const note = document.getElementById('toast');
  note.hidden = true;
  note.removeAttribute('style');
});
