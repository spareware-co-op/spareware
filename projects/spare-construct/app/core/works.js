// What of the demo's frame the live page keeps: the demo's commands that still mean something here
// (anything else would change sample data) and the screens this page draws itself (every other one
// says it is not connected yet). Pure, with no page: the frame's click guard (core/frame.js), the
// ribbon (core/ribbon.js) and the ribbon's check (core/ribbon-check.js, which Node tries in
// server/tests/browser/check_ribbon_real.mjs) all read these same two lists.

const WORKS = new Set([
  'go', 'view', 'vtab', 'vclose', 'vcloseothers', 'browser', 'uipal', 'dockreset', 'pref', 'zoom',
  'tool', 'dtool', 'seltool', 'deselect', 'closeAll', 'dgclose', 'discmenu', 'account', 'vbmenu',
  'detailset', 'disc', 'warnlist',
]);
const LIVE_SCREENS = ['plan', '3d'];

export { LIVE_SCREENS, WORKS };
