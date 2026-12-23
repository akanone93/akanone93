/** The list with 10,000 rows: rows in the page, time to the first drawing, time per jump, empty frames, sorting (QLT-009). */
const { chromium, open, finish } = require('./lib.cjs');

/** Runs in the page: jumps through the whole list and measures two frames per jump. */
async function scroll(wide) {
  const rows = () => document.querySelectorAll(wide ? 'tbody tr:not([aria-hidden])' : 'main ul li, ul.divide-y > li').length;
  const steps = wide ? 240 : 60;
  const way = document.documentElement.scrollHeight - innerHeight;
  const times = [];
  let empty = 0;
  for (let i = 1; i <= steps; i++) {
    const start = performance.now();
    scrollTo(0, wide ? Math.round((way * i) / steps) : scrollY + 700);
    await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    times.push(performance.now() - start);
    if (wide && document.elementFromPoint(innerWidth / 2, innerHeight / 2)?.closest('tr[aria-hidden]')) empty++;
  }
  times.sort((a, b) => a - b);
  return { rows: rows(), elements: document.querySelectorAll('*').length, median: times[times.length >> 1], longest: times.at(-1), empty };
}

(async () => {
  const browser = await chromium.launch();
  const faults = [];
  for (const width of [1280, 390]) {
    const wide = width >= 768;
    const start = Date.now();
    const { page, errors, close } = await open(browser, 'list', { width, wait: 0, still: false });
    await page.waitForSelector(wide ? 'tbody tr a' : 'ul li a');
    const first = Date.now() - start;
    const r = await page.evaluate(scroll, wide);
    let sort = 0;
    if (wide) {
      await page.evaluate(() => scrollTo(0, 0));
      const s = Date.now();
      await page.getByRole('button', { name: 'Amount' }).click();
      await page.waitForSelector('th[aria-sort]');
      sort = Date.now() - s;
    }
    console.log(`${width} px: first drawing ${first} ms; ${r.rows} rows and ${r.elements} elements in the page; jump median ${r.median.toFixed(1)} ms, longest ${r.longest.toFixed(1)} ms; empty frames ${r.empty}; sorting ${sort} ms`);
    if (r.empty || r.longest > 100 || first > 2500 || sort > 200 || errors.length) faults.push(`${width} px: outside the bounds ${errors.join('; ')}`);
    await close();
  }
  await browser.close();
  finish('list', 2, faults);
})();
