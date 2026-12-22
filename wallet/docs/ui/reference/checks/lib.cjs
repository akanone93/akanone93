/** Shared by the checks: the views of the sample and a browser page that opens one of them. */
const { chromium } = require('playwright');
const path = require('node:path');

const VIEWS = ['today', 'list', 'queue', 'change', 'customer', 'movement', 'ledger', 'system', 'wall', 'business', 'waiting', 'safety', 'look', 'report', 'parts'];
const FILE = `file://${path.resolve('dist/reference.html')}`;

/** Runs `work` for every job, at most `at` at the same time. */
async function each(jobs, at, work) {
  const left = [...jobs];
  await Promise.all(Array.from({ length: at }, async () => {
    while (left.length) await work(left.shift());
  }));
}

/** Opens a view and returns the page with the list of its errors. */
async function open(browser, view, { width = 1280, height = 860, dir = 'ltr', still = true, wait = 600, url = FILE, setup, ...rest } = {}) {
  const context = await browser.newContext({ viewport: { width, height }, reducedMotion: still ? 'reduce' : 'no-preference', ...rest });
  if (setup) await context.addInitScript(setup);
  await context.addInitScript((d) => document.addEventListener('DOMContentLoaded', () => { document.documentElement.dir = d; }), dir);
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e).slice(0, 200)));
  await page.goto(`${url}#${view}`);
  await page.waitForTimeout(wait);
  return { page, errors, close: () => context.close() };
}

/** Ends the program with a number that tells a script whether the check passed. */
function finish(name, count, faults) {
  for (const f of faults) console.log(f);
  console.log(`${name}: ${count} checked, ${faults.length} with faults`);
  process.exitCode = faults.length ? 1 : 0;
}

module.exports = { chromium, VIEWS, each, open, finish };
