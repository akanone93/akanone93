/**
 * Every view at every width, left to right and right to left: nothing sticks out sideways, no words
 * lie on other words, no error.
 *   node checks/widths.cjs [320,390,768] [ltr,rtl]
 */
const { chromium, VIEWS, each, open, finish } = require('./lib.cjs');
const widths = (process.argv[2] ?? '320,360,390,768,1024,1280,1536,1800').split(',').map(Number);
const dirs = (process.argv[3] ?? 'ltr,rtl').split(',');

/** Runs in the page: words whose visible parts lie on each other, outside pictures and floating bars. */
function clashes() {
  const boxes = [];
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) {
    const e = walk.currentNode.parentElement;
    if (!walk.currentNode.data.trim() || e.closest('svg,.sr-only,[aria-hidden]') || getComputedStyle(e).visibility === 'hidden') continue;
    let clip = [-1e6, -1e6, 1e6, 1e6];
    let floats = false;
    for (let a = e; a; a = a.parentElement) {
      const s = getComputedStyle(a);
      if (s.position === 'fixed' || s.position === 'sticky' || s.opacity === '0') floats = true;
      if (s.overflowX !== 'visible') {
        const b = a.getBoundingClientRect();
        clip = [Math.max(clip[0], b.left), Math.max(clip[1], b.top), Math.min(clip[2], b.right), Math.min(clip[3], b.bottom)];
      }
    }
    if (floats) continue;
    const range = document.createRange();
    range.selectNodeContents(walk.currentNode);
    for (const r of range.getClientRects()) {
      const box = [Math.max(r.left, clip[0]), Math.max(r.top, clip[1]) + 2, Math.min(r.right, clip[2]), Math.min(r.bottom, clip[3]) - 2];
      if (box[2] - box[0] > 2 && box[3] - box[1] > 2) boxes.push({ box, text: walk.currentNode.data.trim().slice(0, 24), e });
    }
  }
  boxes.sort((a, b) => a.box[1] - b.box[1]);
  const out = [];
  for (let i = 0; i < boxes.length; i++) {
    for (let k = i + 1; k < boxes.length && boxes[k].box[1] < boxes[i].box[3]; k++) {
      const [a, b] = [boxes[i].box, boxes[k].box];
      if (boxes[i].e === boxes[k].e) continue;
      if (Math.min(a[2], b[2]) - Math.max(a[0], b[0]) > 3 && Math.min(a[3], b[3]) - Math.max(a[1], b[1]) > 3) out.push(`"${boxes[i].text}" on "${boxes[k].text}"`);
    }
  }
  return out.slice(0, 4);
}

/** Runs in the page: the overflow of the page and the elements that cause it. */
function overflow() {
  const over = document.documentElement.scrollWidth - document.documentElement.clientWidth;
  const out = [];
  for (const e of document.querySelectorAll('body *')) {
    const box = e.getBoundingClientRect();
    if (!box.width || (box.right <= innerWidth + 1 && box.left >= -1)) continue;
    if (getComputedStyle(e).position === 'fixed' || e.closest('.sr-only,[aria-hidden]')) continue;
    let a = e.parentElement;
    while (a && getComputedStyle(a).overflowX === 'visible') a = a.parentElement;
    if (!a) out.push(`${e.tagName} ${String(e.className?.baseVal ?? e.className).slice(0, 60)}`);
  }
  return { over, out: out.slice(0, 3) };
}

(async () => {
  const browser = await chromium.launch();
  const jobs = dirs.flatMap((dir) => widths.flatMap((width) => VIEWS.map((view) => ({ dir, width, view }))));
  const faults = [];
  await each(jobs, 6, async ({ dir, width, view }) => {
    const { page, errors, close } = await open(browser, view, { width, dir, wait: 500 });
    const { over, out } = await page.evaluate(overflow);
    const words = await page.evaluate(clashes);
    if (over > 0 || out.length || errors.length) faults.push(`${view} ${width} ${dir}: ${over} px too wide; ${out.join('; ')} ${errors.join('; ')}`);
    if (words.length) faults.push(`${view} ${width} ${dir}: ${words.join('; ')}`);
    await close();
  });
  await browser.close();
  finish('widths', jobs.length, faults);
})();
