/**
 * Every view on a computer and on a phone against WCAG 2.2 AA and the good practice rules of axe-core.
 *   node checks/axe.cjs [today,queue]
 */
const fs = require('node:fs');
const { chromium, VIEWS, each, open, finish } = require('./lib.cjs');
const source = fs.readFileSync(require.resolve('axe-core/axe.min.js'), 'utf8');
const views = process.argv[2]?.split(',') ?? VIEWS;

(async () => {
  const browser = await chromium.launch();
  const jobs = views.flatMap((view) => [1280, 390].map((width) => ({ view, width })));
  const faults = [];
  await each(jobs, 6, async ({ view, width }) => {
    const { page, close } = await open(browser, view, { width, wait: 900, bypassCSP: true });
    await page.evaluate(source);
    const { violations } = await page.evaluate(() => axe.run(document, { runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice'] }));
    for (const v of violations) faults.push(`${view} ${width}: ${v.impact} ${v.id}, ${v.nodes.length} places, first ${v.nodes[0].html.slice(0, 160).replace(/\s+/g, ' ')}`);
    await close();
  });
  await browser.close();
  finish('axe', jobs.length, faults);
})();
