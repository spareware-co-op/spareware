console.log('\n   Before signing in');
// Covers: app/connect.js app/core/hub.js app/core/open.js server/src/directory.rs server/src/recent.rs
//   /projects/kit/services/accounts/
const stranger = await (await browser.newContext()).newPage();
await stranger.goto(base);
await stranger.waitForSelector('#stack-signin a[href="/auth/login"]');
check(!(await stranger.locator('#app').isVisible()), 'the page offers sign-in and shows nothing else');
await shot(stranger, 'sign-in');

