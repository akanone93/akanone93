/**
 * Serves the strict build with the content policy of the portals (SCR-070) and counts everything the
 * browser refuses, also in menus, panels and lists that open. Needs: npm run strict.
 * At the end it plants three violations, to prove that the counter sees them.
 */
const http = require('node:http');
const fs = require('node:fs');
const path = require('node:path');
const { chromium, VIEWS, each, open, finish } = require('./lib.cjs');

const POLICY = [
  "default-src 'none'", "script-src 'self'", "style-src 'self'", "font-src 'self'", "img-src 'self'", "connect-src 'self'",
  "base-uri 'none'", "form-action 'none'", "frame-ancestors 'none'", "require-trusted-types-for 'script'", "trusted-types 'none'",
].join('; ');
const TYPE = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.woff': 'font/woff' };
const root = path.resolve('dist-strict');

const server = http.createServer((request, response) => {
  const file = path.join(root, request.url === '/' ? 'index.html' : decodeURIComponent(request.url.split('?')[0]));
  if (!file.startsWith(root) || !fs.existsSync(file)) return response.writeHead(404).end();
  response.writeHead(200, { 'content-type': TYPE[path.extname(file)] ?? 'application/octet-stream', 'content-security-policy': POLICY, 'x-content-type-options': 'nosniff' });
  fs.createReadStream(file).pipe(response);
});

/** Opens what a view can open. */
const button = (page, name) => page.getByRole('button', { name, exact: true }).click();
const OPEN = {
  today: async (p) => { await p.keyboard.press('Control+K'); await p.waitForTimeout(250); },
  change: (p) => button(p, 'Sign'),
  look: (p) => button(p, 'Look and sign'),
  safety: async (p) => { await button(p, 'Stop something'); await p.waitForTimeout(350); await p.getByRole('combobox').first().click(); },
  movement: (p) => p.getByRole('button', { name: /Confirmed/ }).click(),
  parts: async (p) => { for (const box of await p.getByRole('combobox').all()) { await box.click().catch(() => {}); await p.waitForTimeout(150); await p.keyboard.press('Escape'); } },
};
const listen = () => { window.refused = []; addEventListener('securitypolicyviolation', (e) => window.refused.push(`${e.effectiveDirective} ${e.blockedURI} ${e.sample.slice(0, 60)}`)); };

server.listen(0, async () => {
  const url = `http://127.0.0.1:${server.address().port}/`;
  const browser = await chromium.launch();
  const jobs = VIEWS.flatMap((view) => [1280, 390].map((width) => ({ view, width })));
  const faults = [];
  await each(jobs, 4, async ({ view, width }) => {
    const { page, errors, close } = await open(browser, view, { width, url, setup: listen, still: false });
    if (OPEN[view]) await OPEN[view](page).catch((e) => errors.push(String(e).slice(0, 160)));
    await page.waitForTimeout(300);
    if ((await page.evaluate(() => document.body.innerText.length)) < 200) errors.push('the page is nearly empty');
    for (const x of [...(await page.evaluate(() => window.refused)), ...errors]) faults.push(`${view} ${width}: ${x}`);
    await close();
  });
  const { page, close } = await open(browser, 'today', { url, setup: listen });
  const planted = await page.evaluate(async () => {
    const start = window.refused.length;
    const style = document.createElement('style');
    style.textContent = 'body{color:red}';
    document.head.append(style);
    try { const script = document.createElement('script'); script.textContent = 'window.planted=1'; document.head.append(script); } catch { /* refused, as it should be */ }
    try { document.createElement('div').innerHTML = '<b>x</b>'; } catch { /* refused, as it should be */ }
    await new Promise((r) => setTimeout(r, 200));
    return { seen: window.refused.length - start, ran: window.planted === 1 };
  });
  if (planted.seen !== 3 || planted.ran) faults.push(`the counter saw ${planted.seen} of 3 planted violations`);
  await close();
  await browser.close();
  server.close();
  finish('policy', jobs.length, faults);
});
